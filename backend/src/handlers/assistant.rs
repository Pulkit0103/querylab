//! AI SQL assistant: Explain, Fix, workspace settings and usage.

use axum::{extract::State, Json};
use uuid::Uuid;

use crate::{
    errors::AppResult,
    models::{
        assistant::{
            AssistantReply, AssistantUsage, ExplainRequest, FixRequest, UpdateWorkspaceAssistant,
            WorkspaceAssistant,
        },
        workspaces::WorkspaceScope,
    },
    services::{assistant::AssistantService, auth::AuthUser},
    state::AppState,
    utils::validation::{ApiPath, ApiQuery, ValidatedJson},
};

pub async fn explain(
    State(state): State<AppState>,
    user: AuthUser,
    ValidatedJson(req): ValidatedJson<ExplainRequest>,
) -> AppResult<Json<AssistantReply>> {
    Ok(Json(
        AssistantService::new(&state).explain(&user, &req).await?,
    ))
}

pub async fn fix(
    State(state): State<AppState>,
    user: AuthUser,
    ValidatedJson(req): ValidatedJson<FixRequest>,
) -> AppResult<Json<AssistantReply>> {
    Ok(Json(AssistantService::new(&state).fix(&user, &req).await?))
}

pub async fn usage(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(scope): ApiQuery<WorkspaceScope>,
) -> AppResult<Json<AssistantUsage>> {
    Ok(Json(
        AssistantService::new(&state)
            .usage(&user, scope.workspace_id)
            .await?,
    ))
}

pub async fn workspace_settings(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<Json<WorkspaceAssistant>> {
    Ok(Json(
        AssistantService::new(&state)
            .workspace_settings(&user, id)
            .await?,
    ))
}

pub async fn update_workspace_settings(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
    ValidatedJson(req): ValidatedJson<UpdateWorkspaceAssistant>,
) -> AppResult<Json<WorkspaceAssistant>> {
    Ok(Json(
        AssistantService::new(&state)
            .update_workspace(&user, id, &req)
            .await?,
    ))
}
