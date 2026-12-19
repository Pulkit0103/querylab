//! Scheduled queries.

use axum::{extract::State, http::StatusCode, Json};
use uuid::Uuid;

use crate::{
    errors::AppResult,
    models::{
        schedules::{Schedule, ScheduleRequest, ScheduleRun, UpdateSchedule},
        workspaces::WorkspaceScope,
    },
    services::{auth::AuthUser, schedules::ScheduleService},
    state::AppState,
    utils::validation::{ApiPath, ApiQuery, ValidatedJson},
};

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(scope): ApiQuery<WorkspaceScope>,
) -> AppResult<Json<Vec<Schedule>>> {
    Ok(Json(
        ScheduleService::new(&state)
            .list(user.user_id, scope.workspace_id)
            .await?,
    ))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ValidatedJson(req): ValidatedJson<ScheduleRequest>,
) -> AppResult<(StatusCode, Json<Schedule>)> {
    let s = ScheduleService::new(&state)
        .create(user.user_id, &req)
        .await?;
    Ok((StatusCode::CREATED, Json(s)))
}

pub async fn get(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<Json<Schedule>> {
    Ok(Json(
        ScheduleService::new(&state).get(user.user_id, id).await?,
    ))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
    ValidatedJson(req): ValidatedJson<UpdateSchedule>,
) -> AppResult<Json<Schedule>> {
    Ok(Json(
        ScheduleService::new(&state)
            .update(user.user_id, id, &req)
            .await?,
    ))
}

pub async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<StatusCode> {
    ScheduleService::new(&state)
        .delete(user.user_id, id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn runs(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<Json<Vec<ScheduleRun>>> {
    Ok(Json(
        ScheduleService::new(&state).runs(user.user_id, id).await?,
    ))
}

pub async fn run_now(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<Json<ScheduleRun>> {
    Ok(Json(
        ScheduleService::new(&state)
            .run_now(user.user_id, id)
            .await?,
    ))
}
