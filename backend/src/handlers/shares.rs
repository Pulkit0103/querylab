//! Read-only share links.

use axum::{
    extract::State,
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use uuid::Uuid;

use crate::{
    errors::AppResult,
    middleware::client_ip::ClientIp,
    models::{
        shares::{CreateShare, CreatedShare, ShareLink},
        workspaces::WorkspaceScope,
    },
    services::{auth::AuthUser, shares::ShareService},
    state::AppState,
    utils::validation::{ApiPath, ApiQuery, ValidatedJson},
};

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ValidatedJson(req): ValidatedJson<CreateShare>,
) -> AppResult<(StatusCode, Json<CreatedShare>)> {
    let created = ShareService::new(&state).create(&user, &req).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    ApiQuery(scope): ApiQuery<WorkspaceScope>,
) -> AppResult<Json<Vec<ShareLink>>> {
    Ok(Json(
        ShareService::new(&state)
            .list(user.user_id, scope.workspace_id)
            .await?,
    ))
}

pub async fn revoke(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<Json<ShareLink>> {
    Ok(Json(
        ShareService::new(&state).revoke(user.user_id, id).await?,
    ))
}

pub async fn refresh(
    State(state): State<AppState>,
    user: AuthUser,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<Json<ShareLink>> {
    Ok(Json(ShareService::new(&state).refresh(&user, id).await?))
}

/// Public, no account: the snapshot behind a link.
pub async fn open(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    ApiPath(token): ApiPath<String>,
) -> AppResult<Response> {
    state.query_limiter.check(&format!("share:{ip}")).await?;
    let share = ShareService::new(&state).open(&token).await?;
    let mut res = Json(share).into_response();
    let headers = res.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    // Shared snapshots are for the people given the link, not search engines.
    headers.insert(
        "x-robots-tag",
        HeaderValue::from_static("noindex, nofollow"),
    );
    Ok(res)
}
