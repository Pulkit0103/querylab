//! Personal API tokens.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::models::api_tokens::ApiToken;

const COLUMNS: &str = "id, name, prefix, scope, expires_at, last_used_at, revoked_at, created_at";

pub struct NewToken<'a> {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: &'a str,
    pub token_hash: &'a [u8],
    pub prefix: &'a str,
    pub scope: &'a str,
    pub expires_at: Option<DateTime<Utc>>,
}

pub async fn insert(db: &PgPool, t: &NewToken<'_>) -> Result<ApiToken, sqlx::Error> {
    sqlx::query_as(&format!(
        "INSERT INTO api_tokens (id, user_id, name, token_hash, prefix, scope, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {COLUMNS}"
    ))
    .bind(t.id)
    .bind(t.user_id)
    .bind(t.name)
    .bind(t.token_hash)
    .bind(t.prefix)
    .bind(t.scope)
    .bind(t.expires_at)
    .fetch_one(db)
    .await
}

pub async fn list(db: &PgPool, user_id: Uuid) -> Result<Vec<ApiToken>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM api_tokens WHERE user_id = $1 ORDER BY created_at DESC"
    ))
    .bind(user_id)
    .fetch_all(db)
    .await
}

pub async fn count_live(db: &PgPool, user_id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM api_tokens WHERE user_id = $1 AND revoked_at IS NULL \
         AND (expires_at IS NULL OR expires_at > now())",
    )
    .bind(user_id)
    .fetch_one(db)
    .await
}

/// Revokes one of the user's tokens; false when there is none.
pub async fn revoke(db: &PgPool, user_id: Uuid, id: Uuid) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query(
        "UPDATE api_tokens SET revoked_at = coalesce(revoked_at, now()) WHERE id = $1 AND user_id = $2",
    )
    .bind(id)
    .bind(user_id)
    .execute(db)
    .await?
    .rows_affected()
        > 0)
}

/// What a live token authenticates as.
#[derive(Debug, sqlx::FromRow)]
pub struct TokenOwner {
    pub token_id: Uuid,
    pub scope: String,
    pub last_used_at: Option<DateTime<Utc>>,
    pub user_id: Uuid,
    pub email: String,
    pub display_name: Option<String>,
    pub is_demo: bool,
}

pub async fn find_live(db: &PgPool, token_hash: &[u8]) -> Result<Option<TokenOwner>, sqlx::Error> {
    sqlx::query_as(
        "SELECT t.id AS token_id, t.scope, t.last_used_at, u.id AS user_id, u.email, u.display_name, u.is_demo \
         FROM api_tokens t JOIN users u ON u.id = t.user_id \
         WHERE t.token_hash = $1 AND t.revoked_at IS NULL AND (t.expires_at IS NULL OR t.expires_at > now()) \
         AND u.suspended_at IS NULL",
    )
    .bind(token_hash)
    .fetch_optional(db)
    .await
}

pub async fn touch(db: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE api_tokens SET last_used_at = now() WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}
