//! Personal API tokens.

use axum::{extract::State, http::StatusCode, Json};
use uuid::Uuid;

use crate::{
    errors::AppResult,
    models::api_tokens::{ApiToken, CreateToken, CreatedToken},
    services::{api_tokens::ApiTokenService, auth::AuthUser},
    state::AppState,
    utils::validation::{ApiPath, ValidatedJson},
};

pub async fn list(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<ApiToken>>> {
    Ok(Json(ApiTokenService::new(&state).list(user.user_id).await?))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ValidatedJson(req): ValidatedJson<CreateToken>,
) -> AppResult<(StatusCode, Json<CreatedToken>)> {
    let created = ApiTokenService::new(&state).create(&user, &req).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn revoke(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<StatusCode> {
    ApiTokenService::new(&state)
        .revoke(user.user_id, id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
