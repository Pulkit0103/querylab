//! Charts and dashboards.

use axum::{extract::State, http::StatusCode, Json};
use uuid::Uuid;

use crate::{
    errors::AppResult,
    models::{
        dashboards::{
            Dashboard, DashboardDetail, DashboardRequest, LayoutRequest, UpdateDashboard,
            UpdateWidget, Widget, WidgetRequest,
        },
        query::QueryResult,
        workspaces::WorkspaceScope,
    },
    services::{auth::AuthUser, dashboards::DashboardService},
    state::AppState,
    utils::validation::{ApiPath, ApiQuery, ValidatedJson},
};

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(scope): ApiQuery<WorkspaceScope>,
) -> AppResult<Json<Vec<Dashboard>>> {
    Ok(Json(
        DashboardService::new(&state)
            .list(user.user_id, scope.workspace_id)
            .await?,
    ))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ValidatedJson(req): ValidatedJson<DashboardRequest>,
) -> AppResult<(StatusCode, Json<DashboardDetail>)> {
    let d = DashboardService::new(&state)
        .create(user.user_id, &req)
        .await?;
    Ok((StatusCode::CREATED, Json(d)))
}

pub async fn get(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<Json<DashboardDetail>> {
    Ok(Json(
        DashboardService::new(&state).get(user.user_id, id).await?,
    ))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
    ValidatedJson(req): ValidatedJson<UpdateDashboard>,
) -> AppResult<Json<DashboardDetail>> {
    Ok(Json(
        DashboardService::new(&state)
            .update(user.user_id, id, &req)
            .await?,
    ))
}

pub async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<StatusCode> {
    DashboardService::new(&state)
        .delete(user.user_id, id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn add_widget(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
    ValidatedJson(req): ValidatedJson<WidgetRequest>,
) -> AppResult<(StatusCode, Json<Widget>)> {
    let w = DashboardService::new(&state)
        .add_widget(user.user_id, id, &req)
        .await?;
    Ok((StatusCode::CREATED, Json(w)))
}

pub async fn update_widget(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath((id, widget_id)): ApiPath<(Uuid, Uuid)>,
    ValidatedJson(req): ValidatedJson<UpdateWidget>,
) -> AppResult<Json<Widget>> {
    Ok(Json(
        DashboardService::new(&state)
            .update_widget(user.user_id, id, widget_id, &req)
            .await?,
    ))
}

pub async fn delete_widget(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath((id, widget_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<StatusCode> {
    DashboardService::new(&state)
        .delete_widget(user.user_id, id, widget_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn reorder(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
    ValidatedJson(req): ValidatedJson<LayoutRequest>,
) -> AppResult<Json<DashboardDetail>> {
    Ok(Json(
        DashboardService::new(&state)
            .reorder(user.user_id, id, &req)
            .await?,
    ))
}

pub async fn run_widget(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath((id, widget_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<Json<QueryResult>> {
    Ok(Json(
        DashboardService::new(&state)
            .run_widget(&user, id, widget_id)
            .await?,
    ))
}
