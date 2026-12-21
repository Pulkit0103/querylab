//! Scheduled queries: run a saved query on a timetable and send the result
//! to Slack or a webhook — always, or as an alert when a condition matches.
//!
//! A schedule runs as the member who created it, always read-only, so it
//! can never do more than that member could by hand. Destination URLs are
//! encrypted at rest and never returned; before every delivery the host is
//! checked against private networks and the request is pinned to the
//! checked address, with redirects off.

use std::time::{Duration, Instant};

use chrono::Utc;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    database::{library as library_repo, schedules as repo, users},
    errors::{AppError, AppResult},
    models::{
        query::ExecuteRequest,
        schedules::{
            condition_matches, next_run, slack_payload, webhook_payload, Condition, Destination,
            Frequency, RunSummary, Schedule, ScheduleRequest, ScheduleRun, UpdateSchedule,
            MAX_SCHEDULES_PER_WORKSPACE, RUN_MAX_ROWS,
        },
        workspaces::Role,
    },
    services::{
        audit::{self, AuditEvent},
        auth::AuthUser,
        authz, execution,
    },
    state::AppState,
    utils::network,
};

fn destination_aad(id: Uuid) -> Vec<u8> {
    format!("schedule-destination:{id}").into_bytes()
}

pub struct ScheduleService<'a> {
    state: &'a AppState,
}

impl<'a> ScheduleService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    fn encrypt_url(&self, id: Uuid, url: &str) -> AppResult<Vec<u8>> {
        self.state
            .cipher
            .encrypt(url.as_bytes(), &destination_aad(id))
            .map_err(|e| AppError::internal(format!("encrypt destination: {e}")))
    }

    fn check_url(&self, raw: &str) -> AppResult<reqwest::Url> {
        network::precheck_web_url(raw, self.state.config.allow_private_networks)
    }

    /// The schedule and the caller's role in its workspace (404 for outsiders).
    async fn load(&self, user_id: Uuid, id: Uuid) -> AppResult<(Schedule, Role)> {
        let schedule = repo::get(&self.state.db, id)
            .await?
            .ok_or(AppError::NotFound("schedule"))?;
        let (role, _) = authz::workspace_role(self.state, user_id, schedule.workspace_id)
            .await
            .map_err(|_| AppError::NotFound("schedule"))?;
        Ok((schedule, role))
    }

    /// The creator or a workspace admin may change a schedule.
    async fn manageable(&self, user_id: Uuid, id: Uuid) -> AppResult<Schedule> {
        let (schedule, role) = self.load(user_id, id).await?;
        if schedule.created_by != user_id && role < Role::Admin {
            return Err(AppError::Forbidden(
                "Only the person who created it or a workspace admin can change this schedule."
                    .into(),
            ));
        }
        Ok(schedule)
    }

    pub async fn list(
        &self,
        user_id: Uuid,
        workspace_id: Option<Uuid>,
    ) -> AppResult<Vec<Schedule>> {
        let workspace_id = authz::resolve_workspace(self.state, user_id, workspace_id).await?;
        Ok(repo::list(&self.state.db, workspace_id).await?)
    }

    pub async fn get(&self, user_id: Uuid, id: Uuid) -> AppResult<Schedule> {
        Ok(self.load(user_id, id).await?.0)
    }

    pub async fn runs(&self, user_id: Uuid, id: Uuid) -> AppResult<Vec<ScheduleRun>> {
        self.load(user_id, id).await?;
        Ok(repo::runs(&self.state.db, id).await?)
    }

    pub async fn create(&self, user_id: Uuid, req: &ScheduleRequest) -> AppResult<Schedule> {
        let db = &self.state.db;
        let workspace_id: Uuid =
            sqlx::query_scalar("SELECT workspace_id FROM saved_queries WHERE id = $1")
                .bind(req.saved_query_id)
                .fetch_optional(db)
                .await?
                .ok_or(AppError::NotFound("saved query"))?;
        authz::workspace_role(self.state, user_id, workspace_id)
            .await
            .map_err(|_| AppError::NotFound("saved query"))?;
        authz::require_role(self.state, user_id, workspace_id, Role::Editor).await?;
        let query = library_repo::get_saved(db, workspace_id, req.saved_query_id)
            .await?
            .ok_or(AppError::NotFound("saved query"))?;
        if query.connection_id.is_none() {
            return Err(AppError::validation(
                "saved_query_id",
                "the saved query has no connection to run on",
            ));
        }
        if repo::count(db, workspace_id).await? >= MAX_SCHEDULES_PER_WORKSPACE {
            return Err(AppError::Conflict(format!(
                "a workspace can have at most {MAX_SCHEDULES_PER_WORKSPACE} schedules"
            )));
        }
        let url = self.check_url(&req.destination_url)?;
        let id = Uuid::new_v4();
        let (minute, hour, weekday) = (
            req.minute.unwrap_or(0),
            req.hour.unwrap_or(9),
            req.weekday.unwrap_or(0),
        );
        let encrypted = self.encrypt_url(id, url.as_str())?;
        repo::insert(
            db,
            &repo::ScheduleRow {
                id,
                workspace_id,
                saved_query_id: req.saved_query_id,
                created_by: user_id,
                name: req.name.trim(),
                frequency: req.frequency.as_str(),
                minute,
                hour,
                weekday,
                condition: req.condition.as_str(),
                threshold: req.threshold.filter(|_| req.condition.needs_threshold()),
                destination: req.destination.as_str(),
                destination_encrypted: &encrypted,
                destination_host: url.host_str().unwrap_or_default(),
                enabled: req.enabled,
                next_run_at: next_run(
                    req.frequency,
                    minute as u32,
                    hour as u32,
                    weekday as u32,
                    Utc::now(),
                ),
            },
        )
        .await?;
        audit::record(
            db,
            AuditEvent::new(Some(user_id), "schedule.created")
                .workspace(Some(workspace_id))
                .target("schedule", id)
                .detail(json!({ "frequency": req.frequency.as_str(), "destination": req.destination.as_str() })),
        )
        .await;
        self.get(user_id, id).await
    }

    pub async fn update(
        &self,
        user_id: Uuid,
        id: Uuid,
        req: &UpdateSchedule,
    ) -> AppResult<Schedule> {
        let db = &self.state.db;
        let current = self.manageable(user_id, id).await?;
        let frequency = req
            .frequency
            .or_else(|| Frequency::parse(&current.frequency))
            .unwrap_or(Frequency::Daily);
        let condition = req
            .condition
            .or_else(|| Condition::parse(&current.condition))
            .unwrap_or(Condition::Always);
        let threshold = match req.threshold {
            Some(t) => t,
            None => current.threshold,
        };
        if condition.needs_threshold() && threshold.is_none() {
            return Err(AppError::validation(
                "threshold",
                "is required for this condition",
            ));
        }
        let destination = req
            .destination
            .or_else(|| Destination::parse(&current.destination))
            .unwrap_or(Destination::Webhook);
        let (encrypted, host) = match &req.destination_url {
            Some(raw) => {
                let url = self.check_url(raw)?;
                (
                    self.encrypt_url(id, url.as_str())?,
                    url.host_str().unwrap_or_default().to_string(),
                )
            }
            None => (
                repo::encrypted_destination(db, id)
                    .await?
                    .ok_or(AppError::NotFound("schedule"))?,
                current.destination_host.clone(),
            ),
        };
        let (minute, hour, weekday) = (
            req.minute.unwrap_or(current.minute),
            req.hour.unwrap_or(current.hour),
            req.weekday.unwrap_or(current.weekday),
        );
        repo::update(
            db,
            &repo::ScheduleRow {
                id,
                workspace_id: current.workspace_id,
                saved_query_id: current.saved_query_id,
                created_by: current.created_by,
                name: req.name.as_deref().map(str::trim).unwrap_or(&current.name),
                frequency: frequency.as_str(),
                minute,
                hour,
                weekday,
                condition: condition.as_str(),
                threshold: threshold.filter(|_| condition.needs_threshold()),
                destination: destination.as_str(),
                destination_encrypted: &encrypted,
                destination_host: &host,
                enabled: req.enabled.unwrap_or(current.enabled),
                // Timing may have changed: plan the next run from now.
                next_run_at: next_run(
                    frequency,
                    minute as u32,
                    hour as u32,
                    weekday as u32,
                    Utc::now(),
                ),
            },
        )
        .await?;
        audit::record(
            db,
            AuditEvent::new(Some(user_id), "schedule.updated")
                .workspace(Some(current.workspace_id))
                .target("schedule", id),
        )
        .await;
        self.get(user_id, id).await
    }

    pub async fn delete(&self, user_id: Uuid, id: Uuid) -> AppResult<()> {
        let schedule = self.manageable(user_id, id).await?;
        repo::delete(&self.state.db, id).await?;
        audit::record(
            &self.state.db,
            AuditEvent::new(Some(user_id), "schedule.deleted")
                .workspace(Some(schedule.workspace_id))
                .target("schedule", id),
        )
        .await;
        Ok(())
    }

    /// "Send now": runs and delivers immediately, whatever the timetable.
    pub async fn run_now(&self, user_id: Uuid, id: Uuid) -> AppResult<ScheduleRun> {
        self.manageable(user_id, id).await?;
        run_schedule(self.state, id, true).await
    }
}

/// Runs one schedule (as its creator, read-only), delivers when the
/// condition matches and records the run.
pub async fn run_schedule(state: &AppState, id: Uuid, manual: bool) -> AppResult<ScheduleRun> {
    let db = &state.db;
    let started_at = Utc::now();
    let started = Instant::now();
    let schedule = repo::get(db, id)
        .await?
        .ok_or(AppError::NotFound("schedule"))?;
    let outcome = execute_and_deliver(state, &schedule).await;
    let duration_ms = Some(started.elapsed().as_millis().min(i32::MAX as u128) as i32);
    let (status, row_count, error) = match &outcome {
        Ok((delivered, rows)) => (
            if *delivered { "delivered" } else { "skipped" },
            Some(*rows),
            None,
        ),
        Err(e) => ("failed", None, Some(e.to_string())),
    };
    if let Some(e) = &error {
        tracing::warn!(schedule_id = %id, error = %e, "scheduled query failed");
    }
    Ok(repo::record_run(
        db,
        &repo::NewRun {
            schedule_id: id,
            started_at,
            status,
            manual,
            row_count,
            duration_ms,
            error: error.as_deref(),
        },
    )
    .await?)
}

/// Returns whether the result was delivered and how many rows it had.
async fn execute_and_deliver(state: &AppState, schedule: &Schedule) -> AppResult<(bool, i32)> {
    let db = &state.db;
    let owner = users::find_by_id(db, schedule.created_by)
        .await?
        .ok_or(AppError::NotFound("schedule owner"))?;
    if owner.suspended_at.is_some() {
        return Err(AppError::Forbidden(
            "the schedule's owner is suspended".into(),
        ));
    }
    let query = library_repo::get_saved(db, schedule.workspace_id, schedule.saved_query_id)
        .await?
        .ok_or(AppError::NotFound("saved query"))?;
    let connection_id = query
        .connection_id
        .ok_or_else(|| AppError::BadRequest("the saved query has no connection".into()))?;
    // Runs as the owner, with what they may do now (a removed member's
    // schedule stops working).
    let user = AuthUser {
        user_id: owner.id,
        session_id: Uuid::nil(),
        email: owner.email.clone(),
        display_name: owner.display_name.clone(),
        demo: owner.is_demo,
        token_scope: None,
    };
    let req = ExecuteRequest {
        connection_id,
        query: query.sql_content.clone(),
        max_rows: Some(RUN_MAX_ROWS),
        timeout_secs: None,
        execution_id: None,
    };
    let outcome = execution::execute_read_only(state, &user, &req).await;
    audit::record(
        db,
        AuditEvent::new(Some(owner.id), "query.executed")
            .connection(connection_id)
            .detail(match &outcome {
                Ok(r) => json!({ "status": "success", "rows": r.row_count, "source": "schedule", "schedule_id": schedule.id }),
                Err(e) => json!({ "status": e.code(), "source": "schedule", "schedule_id": schedule.id }),
            })
            .sql(&req.query),
    )
    .await;
    let result = outcome?;
    let rows = result.row_count.min(i32::MAX as usize) as i32;
    let condition = Condition::parse(&schedule.condition).unwrap_or(Condition::Always);
    if !condition_matches(condition, schedule.threshold, &result.rows) {
        return Ok((false, rows));
    }
    let columns: Vec<String> = result.columns.iter().map(|c| c.name.clone()).collect();
    let summary = RunSummary {
        schedule: &schedule.name,
        query: &query.name,
        columns: &columns,
        rows: &result.rows,
        row_count: result.row_count,
        truncated: result.truncated,
        ran_at: Utc::now(),
        condition,
    };
    let payload = match Destination::parse(&schedule.destination) {
        Some(Destination::Slack) => slack_payload(&summary),
        _ => webhook_payload(&summary),
    };
    deliver(state, schedule.id, &payload).await?;
    Ok((true, rows))
}

async fn deliver(state: &AppState, schedule_id: Uuid, payload: &Value) -> AppResult<()> {
    let encrypted = repo::encrypted_destination(&state.db, schedule_id)
        .await?
        .ok_or(AppError::NotFound("schedule"))?;
    let raw = state
        .cipher
        .decrypt(&encrypted, &destination_aad(schedule_id))
        .map_err(|e| AppError::internal(format!("decrypt destination: {e}")))?;
    let raw = std::str::from_utf8(&raw).map_err(AppError::internal)?;
    let allow_private = state.config.allow_private_networks;
    let url = network::precheck_web_url(raw, allow_private)?;
    let addr = network::resolve_web_destination(&url, allow_private).await?;
    let host = url.host_str().unwrap_or_default().to_string();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .resolve(&host, addr)
        .user_agent("QueryLab-Scheduler/1.0")
        .build()
        .map_err(AppError::internal)?;
    let response = client.post(url).json(payload).send().await.map_err(|e| {
        AppError::TargetUnavailable(format!("delivery to {host} failed: {}", e.without_url()))
    })?;
    let status = response.status();
    if !status.is_success() {
        return Err(AppError::TargetUnavailable(format!(
            "{host} answered {}",
            status.as_u16()
        )));
    }
    Ok(())
}

/// Every 30 seconds, claims due schedules and runs them one by one.
pub fn spawn_scheduler(state: AppState) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            let due = match repo::claim_due(&state.db, 20).await {
                Ok(ids) => ids,
                Err(e) => {
                    tracing::warn!(error = %e, "could not claim due schedules");
                    continue;
                }
            };
            for id in due {
                if let Err(e) = run_schedule(&state, id, false).await {
                    tracing::warn!(schedule_id = %id, error = %e, "could not record a scheduled run");
                }
            }
        }
    });
}
