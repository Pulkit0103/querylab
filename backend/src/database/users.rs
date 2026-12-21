use sqlx::PgPool;
use uuid::Uuid;

use crate::models::user::UserRecord;

const COLUMNS: &str = "id, email, password_hash, display_name, created_at, totp_enabled_at, \
     is_demo, is_platform_admin, suspended_at";

/// The demo account visitors are signed in to, if an operator set one up.
pub async fn find_demo(db: &PgPool) -> Result<Option<UserRecord>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM users WHERE is_demo AND suspended_at IS NULL ORDER BY created_at LIMIT 1"
    ))
    .fetch_optional(db)
    .await
}

/// Every demo account (maintenance resets all of them).
pub async fn demo_ids(db: &PgPool) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar("SELECT id FROM users WHERE is_demo")
        .fetch_all(db)
        .await
}

pub async fn insert(
    db: &PgPool,
    id: Uuid,
    email: &str,
    password_hash: &str,
    display_name: Option<&str>,
) -> Result<UserRecord, sqlx::Error> {
    sqlx::query_as(&format!(
        "INSERT INTO users (id, email, password_hash, display_name) VALUES ($1, $2, $3, $4) RETURNING {COLUMNS}"
    ))
    .bind(id)
    .bind(email)
    .bind(password_hash)
    .bind(display_name)
    .fetch_one(db)
    .await
}

pub async fn find_by_email(db: &PgPool, email: &str) -> Result<Option<UserRecord>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM users WHERE lower(email) = lower($1)"
    ))
    .bind(email)
    .fetch_optional(db)
    .await
}

pub async fn find_by_id(db: &PgPool, id: Uuid) -> Result<Option<UserRecord>, sqlx::Error> {
    sqlx::query_as(&format!("SELECT {COLUMNS} FROM users WHERE id = $1"))
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn update_password_hash(
    db: &PgPool,
    id: Uuid,
    password_hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET password_hash = $2, password_changed_at = now() WHERE id = $1")
        .bind(id)
        .bind(password_hash)
        .execute(db)
        .await?;
    Ok(())
}
