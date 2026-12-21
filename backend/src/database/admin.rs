//! Platform-wide queries for the admin console.

use sqlx::PgPool;
use uuid::Uuid;

use crate::models::admin::{AdminUser, AdminWorkspace, Overview, PAGE_SIZE};

pub async fn overview(db: &PgPool) -> Result<Overview, sqlx::Error> {
    sqlx::query_as(
        "SELECT \
           (SELECT count(*) FROM users) AS users, \
           (SELECT count(*) FROM users WHERE created_at > now() - interval '7 days') AS users_new_7d, \
           (SELECT count(DISTINCT user_id) FROM sessions WHERE last_seen_at > now() - interval '7 days') AS active_users_7d, \
           (SELECT count(DISTINCT user_id) FROM sessions WHERE last_seen_at > now() - interval '30 days') AS active_users_30d, \
           (SELECT count(*) FROM users WHERE suspended_at IS NOT NULL) AS suspended_users, \
           (SELECT count(*) FROM workspaces) AS workspaces, \
           (SELECT count(*) FROM workspaces WHERE NOT personal) AS team_workspaces, \
           (SELECT count(*) FROM database_connections) AS connections, \
           (SELECT count(*) FROM query_history WHERE executed_at > now() - interval '1 day') AS queries_24h, \
           (SELECT count(*) FROM query_history WHERE executed_at > now() - interval '7 days') AS queries_7d, \
           (SELECT count(*) FROM query_history WHERE executed_at > now() - interval '7 days' AND status <> 'success') AS failed_queries_7d, \
           (SELECT count(*) FROM saved_queries) AS saved_queries, \
           (SELECT count(*) FROM dashboards) AS dashboards, \
           (SELECT count(*) FROM query_schedules WHERE enabled) AS schedules, \
           (SELECT count(*) FROM share_links WHERE revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now())) AS active_share_links, \
           (SELECT count(*) FROM api_tokens WHERE revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now())) AS api_tokens",
    )
    .fetch_one(db)
    .await
}

/// Users whose email or name contains `search` (case-insensitive), newest first.
pub async fn users(
    db: &PgPool,
    search: &str,
    offset: i64,
) -> Result<(Vec<AdminUser>, i64), sqlx::Error> {
    const MATCH: &str = "($1 = '' OR position(lower($1) in lower(u.email)) > 0 \
         OR position(lower($1) in lower(coalesce(u.display_name, ''))) > 0)";
    let items = sqlx::query_as(&format!(
        "SELECT u.id, u.email, u.display_name, u.created_at, \
           (SELECT max(s.last_seen_at) FROM sessions s WHERE s.user_id = u.id) AS last_active_at, \
           u.totp_enabled_at IS NOT NULL AS two_factor, u.is_demo, u.is_platform_admin, \
           u.suspended_at, u.suspended_reason, \
           (SELECT count(*) FROM workspace_members m WHERE m.user_id = u.id) AS workspaces, \
           (SELECT count(*) FROM query_history h WHERE h.user_id = u.id AND h.executed_at > now() - interval '30 days') AS queries_30d \
         FROM users u WHERE {MATCH} ORDER BY u.created_at DESC, u.id LIMIT {PAGE_SIZE} OFFSET $2"
    ))
    .bind(search)
    .bind(offset)
    .fetch_all(db)
    .await?;
    let total = sqlx::query_scalar(&format!("SELECT count(*) FROM users u WHERE {MATCH}"))
        .bind(search)
        .fetch_one(db)
        .await?;
    Ok((items, total))
}

pub async fn workspaces(
    db: &PgPool,
    search: &str,
    offset: i64,
) -> Result<(Vec<AdminWorkspace>, i64), sqlx::Error> {
    const MATCH: &str = "($1 = '' OR position(lower($1) in lower(w.name)) > 0)";
    let items = sqlx::query_as(&format!(
        "SELECT w.id, w.name, w.personal, w.created_at, \
           (SELECT u.email FROM workspace_members m JOIN users u ON u.id = m.user_id \
            WHERE m.workspace_id = w.id AND m.role = 'owner' ORDER BY u.created_at LIMIT 1) AS owner_email, \
           (SELECT count(*) FROM workspace_members m WHERE m.workspace_id = w.id) AS members, \
           (SELECT count(*) FROM database_connections c WHERE c.workspace_id = w.id) AS connections, \
           (SELECT count(*) FROM dashboards d WHERE d.workspace_id = w.id) AS dashboards \
         FROM workspaces w WHERE {MATCH} ORDER BY w.created_at DESC, w.id LIMIT {PAGE_SIZE} OFFSET $2"
    ))
    .bind(search)
    .bind(offset)
    .fetch_all(db)
    .await?;
    let total = sqlx::query_scalar(&format!("SELECT count(*) FROM workspaces w WHERE {MATCH}"))
        .bind(search)
        .fetch_one(db)
        .await?;
    Ok((items, total))
}

pub async fn set_suspended(
    db: &PgPool,
    id: Uuid,
    suspended: bool,
    reason: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE users SET suspended_at = CASE WHEN $2 THEN coalesce(suspended_at, now()) END, \
         suspended_reason = CASE WHEN $2 THEN $3 END WHERE id = $1",
    )
    .bind(id)
    .bind(suspended)
    .bind(reason)
    .execute(db)
    .await?;
    Ok(())
}
