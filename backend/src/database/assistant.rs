//! Workspace assistant switches and assistant usage.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

/// One assistant request, as recorded for quotas and reporting.
pub struct UsageRow<'a> {
    pub workspace_id: Uuid,
    pub user_id: Uuid,
    pub demo: bool,
    pub action: &'a str,
    pub provider: &'a str,
    pub model: &'a str,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cached_tokens: i64,
    pub thinking_tokens: i64,
    pub outcome: &'a str,
}

/// `(assistant_enabled, assistant_sample_values)` of a workspace.
pub async fn settings(
    db: &PgPool,
    workspace_id: Uuid,
) -> Result<Option<(bool, bool)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT assistant_enabled, assistant_sample_values FROM workspaces WHERE id = $1",
    )
    .bind(workspace_id)
    .fetch_optional(db)
    .await
}

pub async fn update_settings(
    db: &PgPool,
    workspace_id: Uuid,
    enabled: Option<bool>,
    sample_values: Option<bool>,
) -> Result<(bool, bool), sqlx::Error> {
    sqlx::query_as(
        "UPDATE workspaces \
         SET assistant_enabled = COALESCE($2, assistant_enabled), \
             assistant_sample_values = COALESCE($3, assistant_sample_values) \
         WHERE id = $1 \
         RETURNING assistant_enabled, assistant_sample_values",
    )
    .bind(workspace_id)
    .bind(enabled)
    .bind(sample_values)
    .fetch_one(db)
    .await
}

pub async fn insert_usage(db: &PgPool, row: &UsageRow<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO assistant_usage (id, workspace_id, user_id, demo, action, provider, model, \
         input_tokens, output_tokens, cached_tokens, thinking_tokens, outcome) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(Uuid::new_v4())
    .bind(row.workspace_id)
    .bind(row.user_id)
    .bind(row.demo)
    .bind(row.action)
    .bind(row.provider)
    .bind(row.model)
    .bind(row.input_tokens)
    .bind(row.output_tokens)
    .bind(row.cached_tokens)
    .bind(row.thinking_tokens)
    .bind(row.outcome)
    .execute(db)
    .await?;
    Ok(())
}

/// Start of the current calendar month (UTC), as the database sees it.
pub async fn month_start(db: &PgPool) -> Result<DateTime<Utc>, sqlx::Error> {
    sqlx::query_scalar("SELECT date_trunc('month', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'")
        .fetch_one(db)
        .await
}

/// `(tokens, requests)` a workspace used since `since`.
pub async fn workspace_usage(
    db: &PgPool,
    workspace_id: Uuid,
    since: DateTime<Utc>,
) -> Result<(i64, i64), sqlx::Error> {
    sqlx::query_as(
        "SELECT COALESCE(sum(input_tokens + output_tokens), 0)::bigint, count(*) \
         FROM assistant_usage WHERE workspace_id = $1 AND created_at >= $2",
    )
    .bind(workspace_id)
    .bind(since)
    .fetch_one(db)
    .await
}

/// Requests made by every demo account today (UTC).
pub async fn demo_requests_today(db: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM assistant_usage \
         WHERE demo AND created_at >= date_trunc('day', now() AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'",
    )
    .fetch_one(db)
    .await
}
