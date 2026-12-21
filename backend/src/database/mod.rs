//! Application metadata database (PostgreSQL): pool, migrations and
//! repositories. Repositories contain SQL only; business rules live in
//! `services`. All statements are parameterised.

pub mod account;
pub mod admin;
pub mod api_tokens;
pub mod assistant;
pub mod audit;
pub mod connections;
pub mod dashboards;
pub mod data_jobs;
pub mod demo;
pub mod diagrams;
pub mod library;
pub mod migrations;
pub mod performance;
pub mod schedules;
pub mod sessions;
pub mod shares;
pub mod users;
pub mod workspace;
pub mod workspaces;

use std::time::Duration;

use sqlx::{migrate::Migrator, postgres::PgPoolOptions, PgPool};

use crate::config::Config;

pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Creates the metadata connection pool. Connections are established lazily so
/// the API can start (and report a degraded health status) even if the
/// database is temporarily unavailable.
pub fn create_pool(config: &Config) -> Result<PgPool, sqlx::Error> {
    // Keep a few warm connections: establishing one costs a TLS + SCRAM
    // handshake (and a new server process), which would otherwise land on the
    // request path.
    PgPoolOptions::new()
        .max_connections(config.database_max_connections)
        .min_connections(
            config
                .database_min_connections
                .min(config.database_max_connections),
        )
        .acquire_timeout(config.database_acquire_timeout)
        .idle_timeout(config.database_idle_timeout)
        .max_lifetime(config.database_max_lifetime)
        .connect_lazy(&config.database_url)
}

/// Applies pending migrations, retrying while the database comes up (e.g. a
/// container starting alongside the API).
pub async fn migrate(pool: &PgPool, attempts: u32) -> Result<(), sqlx::migrate::MigrateError> {
    let mut delay = Duration::from_millis(500);
    let mut attempt = 1;
    loop {
        match MIGRATOR.run(pool).await {
            Ok(()) => return Ok(()),
            Err(err) if attempt < attempts && is_transient(&err) => {
                tracing::warn!(attempt, error = %err, "migration attempt failed; retrying");
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(Duration::from_secs(5));
                attempt += 1;
            }
            Err(err) => return Err(err),
        }
    }
}

fn is_transient(err: &sqlx::migrate::MigrateError) -> bool {
    matches!(
        err,
        sqlx::migrate::MigrateError::Execute(sqlx::Error::Io(_))
            | sqlx::migrate::MigrateError::Execute(sqlx::Error::PoolTimedOut)
            | sqlx::migrate::MigrateError::Execute(sqlx::Error::Tls(_))
    )
}

/// Lightweight connectivity probe used by health checks. Bounded to two
/// seconds so health endpoints stay responsive when the database is down.
pub async fn ping(pool: &PgPool) -> bool {
    let probe = sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(pool);
    matches!(
        tokio::time::timeout(Duration::from_secs(2), probe).await,
        Ok(Ok(1))
    )
}
