//! Scheduled queries and their runs.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::models::schedules::{
    next_run, Frequency, Schedule, ScheduleRun, MAX_CONSECUTIVE_FAILURES,
};

const COLUMNS: &str =
    "s.id, s.workspace_id, s.saved_query_id, q.name AS query_name, s.created_by, \
     u.display_name AS created_by_name, s.name, s.frequency, s.minute, s.hour, s.weekday, \
     s.condition, s.threshold, s.destination, s.destination_host, s.enabled, s.next_run_at, \
     s.last_run_at, s.last_status, s.consecutive_failures, s.created_at, s.updated_at";

const FROM: &str = "FROM query_schedules s \
     JOIN saved_queries q ON q.id = s.saved_query_id \
     LEFT JOIN users u ON u.id = s.created_by";

/// Every column a schedule stores (insert and full update).
pub struct ScheduleRow<'a> {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub saved_query_id: Uuid,
    pub created_by: Uuid,
    pub name: &'a str,
    pub frequency: &'a str,
    pub minute: i16,
    pub hour: i16,
    pub weekday: i16,
    pub condition: &'a str,
    pub threshold: Option<f64>,
    pub destination: &'a str,
    pub destination_encrypted: &'a [u8],
    pub destination_host: &'a str,
    pub enabled: bool,
    pub next_run_at: DateTime<Utc>,
}

pub async fn insert(db: &PgPool, s: &ScheduleRow<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO query_schedules (id, workspace_id, saved_query_id, created_by, name, frequency, \
         minute, hour, weekday, condition, threshold, destination, destination_encrypted, \
         destination_host, enabled, next_run_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
    )
    .bind(s.id)
    .bind(s.workspace_id)
    .bind(s.saved_query_id)
    .bind(s.created_by)
    .bind(s.name)
    .bind(s.frequency)
    .bind(s.minute)
    .bind(s.hour)
    .bind(s.weekday)
    .bind(s.condition)
    .bind(s.threshold)
    .bind(s.destination)
    .bind(s.destination_encrypted)
    .bind(s.destination_host)
    .bind(s.enabled)
    .bind(s.next_run_at)
    .execute(db)
    .await?;
    Ok(())
}

/// Updates everything but the owner, workspace and query.
pub async fn update(db: &PgPool, s: &ScheduleRow<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE query_schedules SET name = $2, frequency = $3, minute = $4, hour = $5, weekday = $6, \
         condition = $7, threshold = $8, destination = $9, destination_encrypted = $10, \
         destination_host = $11, enabled = $12, next_run_at = $13, \
         consecutive_failures = CASE WHEN $12 AND NOT enabled THEN 0 ELSE consecutive_failures END, \
         updated_at = now() WHERE id = $1",
    )
    .bind(s.id)
    .bind(s.name)
    .bind(s.frequency)
    .bind(s.minute)
    .bind(s.hour)
    .bind(s.weekday)
    .bind(s.condition)
    .bind(s.threshold)
    .bind(s.destination)
    .bind(s.destination_encrypted)
    .bind(s.destination_host)
    .bind(s.enabled)
    .bind(s.next_run_at)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn get(db: &PgPool, id: Uuid) -> Result<Option<Schedule>, sqlx::Error> {
    sqlx::query_as(&format!("SELECT {COLUMNS} {FROM} WHERE s.id = $1"))
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn list(db: &PgPool, workspace_id: Uuid) -> Result<Vec<Schedule>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} {FROM} WHERE s.workspace_id = $1 ORDER BY s.created_at DESC"
    ))
    .bind(workspace_id)
    .fetch_all(db)
    .await
}

pub async fn count(db: &PgPool, workspace_id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM query_schedules WHERE workspace_id = $1")
        .bind(workspace_id)
        .fetch_one(db)
        .await
}

pub async fn encrypted_destination(db: &PgPool, id: Uuid) -> Result<Option<Vec<u8>>, sqlx::Error> {
    sqlx::query_scalar("SELECT destination_encrypted FROM query_schedules WHERE id = $1")
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn delete(db: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM query_schedules WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Claims up to `limit` due schedules and moves each to its next time, in
/// one transaction. Rows locked by another instance are skipped, so every
/// run happens exactly once across instances.
pub async fn claim_due(db: &PgPool, limit: i64) -> Result<Vec<Uuid>, sqlx::Error> {
    let mut tx = db.begin().await?;
    let due: Vec<(Uuid, String, i16, i16, i16)> = sqlx::query_as(
        "SELECT id, frequency, minute, hour, weekday FROM query_schedules \
         WHERE enabled AND next_run_at <= now() ORDER BY next_run_at LIMIT $1 \
         FOR UPDATE SKIP LOCKED",
    )
    .bind(limit)
    .fetch_all(&mut *tx)
    .await?;
    let now = Utc::now();
    for (id, frequency, minute, hour, weekday) in &due {
        let freq = Frequency::parse(frequency).unwrap_or(Frequency::Daily);
        let next = next_run(freq, *minute as u32, *hour as u32, *weekday as u32, now);
        sqlx::query("UPDATE query_schedules SET next_run_at = $2 WHERE id = $1")
            .bind(id)
            .bind(next)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(due.into_iter().map(|d| d.0).collect())
}

pub struct NewRun<'a> {
    pub schedule_id: Uuid,
    pub started_at: DateTime<Utc>,
    pub status: &'a str,
    pub manual: bool,
    pub row_count: Option<i32>,
    pub duration_ms: Option<i32>,
    pub error: Option<&'a str>,
}

/// Records a finished run, updates the schedule's status (turning it off
/// after too many failures in a row) and keeps the last 100 runs.
pub async fn record_run(db: &PgPool, r: &NewRun<'_>) -> Result<ScheduleRun, sqlx::Error> {
    let mut tx = db.begin().await?;
    let run: ScheduleRun = sqlx::query_as(
        "INSERT INTO schedule_runs (id, schedule_id, started_at, finished_at, status, manual, row_count, duration_ms, error) \
         VALUES ($1, $2, $3, now(), $4, $5, $6, $7, $8) \
         RETURNING id, schedule_id, started_at, finished_at, status, manual, row_count, duration_ms, error",
    )
    .bind(Uuid::new_v4())
    .bind(r.schedule_id)
    .bind(r.started_at)
    .bind(r.status)
    .bind(r.manual)
    .bind(r.row_count)
    .bind(r.duration_ms)
    .bind(r.error)
    .fetch_one(&mut *tx)
    .await?;
    let failed = r.status == "failed";
    sqlx::query(
        "UPDATE query_schedules SET last_run_at = now(), last_status = $2, \
         consecutive_failures = CASE WHEN $3 THEN consecutive_failures + 1 ELSE 0 END, \
         enabled = enabled AND NOT ($3 AND consecutive_failures + 1 >= $4) \
         WHERE id = $1",
    )
    .bind(r.schedule_id)
    .bind(r.status)
    .bind(failed)
    .bind(MAX_CONSECUTIVE_FAILURES)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM schedule_runs WHERE schedule_id = $1 AND id NOT IN \
         (SELECT id FROM schedule_runs WHERE schedule_id = $1 ORDER BY started_at DESC LIMIT 100)",
    )
    .bind(r.schedule_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(run)
}

pub async fn runs(db: &PgPool, schedule_id: Uuid) -> Result<Vec<ScheduleRun>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, schedule_id, started_at, finished_at, status, manual, row_count, duration_ms, error \
         FROM schedule_runs WHERE schedule_id = $1 ORDER BY started_at DESC LIMIT 50",
    )
    .bind(schedule_id)
    .fetch_all(db)
    .await
}
