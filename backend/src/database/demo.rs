//! Maintenance queries for shared demo accounts.

use sqlx::PgPool;
use uuid::Uuid;

/// Personal workspaces of the given (demo) users.
const DEMO_WORKSPACES: &str = "SELECT w.id FROM workspaces w \
     JOIN workspace_members m ON m.workspace_id = w.id \
     WHERE w.personal AND m.user_id = ANY($1)";

/// Deletes what visitors left behind more than `max_age_hours` ago: history,
/// saved plans, finished data jobs and the saved queries, folders and
/// snippets of the demo accounts' personal workspaces. Connections stay.
/// Returns the number of rows removed.
pub async fn purge(db: &PgPool, users: &[Uuid], max_age_hours: i32) -> Result<u64, sqlx::Error> {
    let mut tx = db.begin().await?;
    let mut removed = 0;
    let statements = [
        "DELETE FROM query_history WHERE user_id = ANY($1) \
         AND executed_at < now() - make_interval(hours => $2)"
            .to_string(),
        "DELETE FROM saved_plans WHERE user_id = ANY($1) \
         AND created_at < now() - make_interval(hours => $2)"
            .to_string(),
        "DELETE FROM data_jobs WHERE user_id = ANY($1) AND status <> 'running' \
         AND coalesce(finished_at, started_at) < now() - make_interval(hours => $2)"
            .to_string(),
        format!(
            "DELETE FROM saved_queries WHERE workspace_id IN ({DEMO_WORKSPACES}) \
             AND created_at < now() - make_interval(hours => $2)"
        ),
        format!(
            "DELETE FROM snippets WHERE workspace_id IN ({DEMO_WORKSPACES}) \
             AND created_at < now() - make_interval(hours => $2)"
        ),
        format!(
            "DELETE FROM query_collections WHERE workspace_id IN ({DEMO_WORKSPACES}) \
             AND created_at < now() - make_interval(hours => $2)"
        ),
        format!(
            "DELETE FROM dashboards WHERE workspace_id IN ({DEMO_WORKSPACES}) \
             AND created_at < now() - make_interval(hours => $2)"
        ),
    ];
    for sql in &statements {
        removed += sqlx::query(sql)
            .bind(users)
            .bind(max_age_hours)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    }
    tx.commit().await?;
    Ok(removed)
}

/// Saved queries of a workspace by name (to build the example dashboard).
pub async fn saved_by_name(
    db: &PgPool,
    workspace_id: Uuid,
) -> Result<Vec<(String, Uuid)>, sqlx::Error> {
    sqlx::query_as("SELECT name, id FROM saved_queries WHERE workspace_id = $1")
        .bind(workspace_id)
        .fetch_all(db)
        .await
}

/// The demo account's personal workspace, the number of saved queries in it
/// and its first connection (the one the examples run against).
pub async fn seed_target(
    db: &PgPool,
    user: Uuid,
) -> Result<Option<(Uuid, i64, Option<Uuid>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT w.id, \
                (SELECT count(*) FROM saved_queries q WHERE q.workspace_id = w.id), \
                (SELECT c.id FROM database_connections c WHERE c.workspace_id = w.id \
                 ORDER BY c.created_at LIMIT 1) \
         FROM workspaces w JOIN workspace_members m ON m.workspace_id = w.id \
         WHERE w.personal AND m.user_id = $1 LIMIT 1",
    )
    .bind(user)
    .fetch_optional(db)
    .await
}
