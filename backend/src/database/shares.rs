//! Share links.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{types::Json, PgPool};
use uuid::Uuid;

use crate::models::shares::ShareLink;

const COLUMNS: &str =
    "s.id, s.workspace_id, s.created_by, u.display_name AS created_by_name, s.kind, \
     s.saved_query_id, s.dashboard_id, s.title, s.include_sql, s.snapshot_at, s.expires_at, \
     s.revoked_at, s.view_count, s.last_viewed_at, s.created_at";

pub struct NewShare<'a> {
    pub token_hash: &'a [u8],
    pub workspace_id: Uuid,
    pub created_by: Uuid,
    pub kind: &'a str,
    pub saved_query_id: Option<Uuid>,
    pub dashboard_id: Option<Uuid>,
    pub title: &'a str,
    pub include_sql: bool,
    pub snapshot: &'a Value,
    pub expires_at: Option<DateTime<Utc>>,
}

pub async fn insert(db: &PgPool, s: &NewShare<'_>) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO share_links (id, token_hash, workspace_id, created_by, kind, saved_query_id, \
         dashboard_id, title, include_sql, snapshot, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(s.token_hash)
    .bind(s.workspace_id)
    .bind(s.created_by)
    .bind(s.kind)
    .bind(s.saved_query_id)
    .bind(s.dashboard_id)
    .bind(s.title)
    .bind(s.include_sql)
    .bind(Json(s.snapshot))
    .bind(s.expires_at)
    .fetch_one(db)
    .await
}

pub async fn get(db: &PgPool, id: Uuid) -> Result<Option<ShareLink>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM share_links s LEFT JOIN users u ON u.id = s.created_by WHERE s.id = $1"
    ))
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn list(db: &PgPool, workspace_id: Uuid) -> Result<Vec<ShareLink>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM share_links s LEFT JOIN users u ON u.id = s.created_by \
         WHERE s.workspace_id = $1 ORDER BY s.created_at DESC LIMIT 500"
    ))
    .bind(workspace_id)
    .fetch_all(db)
    .await
}

/// Links that still work (not revoked, not expired).
pub async fn count_live(db: &PgPool, workspace_id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM share_links WHERE workspace_id = $1 AND revoked_at IS NULL \
         AND (expires_at IS NULL OR expires_at > now())",
    )
    .bind(workspace_id)
    .fetch_one(db)
    .await
}

pub async fn revoke(db: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE share_links SET revoked_at = coalesce(revoked_at, now()) WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn replace_snapshot(db: &PgPool, id: Uuid, snapshot: &Value) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE share_links SET snapshot = $2, snapshot_at = now() WHERE id = $1")
        .bind(id)
        .bind(Json(snapshot))
        .execute(db)
        .await?;
    Ok(())
}

#[derive(Debug, sqlx::FromRow)]
pub struct OpenedShare {
    pub title: String,
    pub snapshot: Value,
    pub snapshot_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
}

/// A live link by token hash, counting the view.
pub async fn open(db: &PgPool, token_hash: &[u8]) -> Result<Option<OpenedShare>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE share_links SET view_count = view_count + 1, last_viewed_at = now() \
         WHERE token_hash = $1 AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now()) \
         RETURNING title, snapshot, snapshot_at, expires_at",
    )
    .bind(token_hash)
    .fetch_optional(db)
    .await
}
