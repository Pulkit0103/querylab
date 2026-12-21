//! Admin console (platform admins only).

use axum::{extract::State, http::StatusCode, Json};
use uuid::Uuid;

use crate::{
    errors::AppResult,
    models::admin::{AdminSearch, AdminUser, AdminWorkspace, Overview, Page, SuspendRequest},
    services::{admin::AdminService, auth::AuthUser},
    state::AppState,
    utils::validation::{ApiPath, ApiQuery, ValidatedJson},
};

pub async fn overview(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Overview>> {
    Ok(Json(AdminService::new(&state).overview(&user).await?))
}

pub async fn users(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(q): ApiQuery<AdminSearch>,
) -> AppResult<Json<Page<AdminUser>>> {
    Ok(Json(AdminService::new(&state).users(&user, &q).await?))
}

pub async fn workspaces(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(q): ApiQuery<AdminSearch>,
) -> AppResult<Json<Page<AdminWorkspace>>> {
    Ok(Json(AdminService::new(&state).workspaces(&user, &q).await?))
}

pub async fn suspend(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
    ValidatedJson(req): ValidatedJson<SuspendRequest>,
) -> AppResult<StatusCode> {
    AdminService::new(&state)
        .set_suspended(&user, id, true, req.reason.as_deref())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn reinstate(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<StatusCode> {
    AdminService::new(&state)
        .set_suspended(&user, id, false, None)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
