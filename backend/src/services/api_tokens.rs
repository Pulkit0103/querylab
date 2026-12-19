//! Personal API tokens: created and revoked in an interactive session, used
//! as `Authorization: Bearer ql_pat_…` by scripts and integrations.

use chrono::{Duration as ChronoDuration, Utc};
use serde_json::json;
use uuid::Uuid;

use crate::{
    database::api_tokens as repo,
    errors::{AppError, AppResult},
    models::api_tokens::{
        ApiToken, CreateToken, CreatedToken, TokenScope, MAX_TOKENS_PER_USER, TOKEN_PREFIX,
    },
    services::{
        audit::{self, AuditEvent},
        auth::{generate_token, hash_token, AuthUser},
    },
    state::AppState,
};

/// Refresh `last_used_at` at most this often per token.
const TOUCH_INTERVAL_SECS: i64 = 300;

pub struct ApiTokenService<'a> {
    state: &'a AppState,
}

impl<'a> ApiTokenService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub async fn list(&self, user_id: Uuid) -> AppResult<Vec<ApiToken>> {
        Ok(repo::list(&self.state.db, user_id).await?)
    }

    pub async fn create(&self, user: &AuthUser, req: &CreateToken) -> AppResult<CreatedToken> {
        let db = &self.state.db;
        if repo::count_live(db, user.user_id).await? >= MAX_TOKENS_PER_USER {
            return Err(AppError::Conflict(format!(
                "you can have at most {MAX_TOKENS_PER_USER} active tokens; revoke some first"
            )));
        }
        let secret = format!("{TOKEN_PREFIX}{}", generate_token().as_str());
        let token = repo::insert(
            db,
            &repo::NewToken {
                id: Uuid::new_v4(),
                user_id: user.user_id,
                name: req.name.trim(),
                token_hash: &hash_token(&secret),
                prefix: &secret[..TOKEN_PREFIX.len() + 6],
                scope: req.scope.as_str(),
                expires_at: req
                    .expires_in_days
                    .map(|d| Utc::now() + ChronoDuration::days(d.into())),
            },
        )
        .await?;
        audit::record(
            db,
            AuditEvent::new(Some(user.user_id), "api_token.created")
                .target("api_token", token.id)
                .detail(
                    json!({ "scope": req.scope.as_str(), "expires_in_days": req.expires_in_days }),
                ),
        )
        .await;
        Ok(CreatedToken { token, secret })
    }

    pub async fn revoke(&self, user_id: Uuid, id: Uuid) -> AppResult<()> {
        if !repo::revoke(&self.state.db, user_id, id).await? {
            return Err(AppError::NotFound("token"));
        }
        audit::record(
            &self.state.db,
            AuditEvent::new(Some(user_id), "api_token.revoked").target("api_token", id),
        )
        .await;
        Ok(())
    }

    /// Resolves a `ql_pat_…` token to its owner and scope.
    pub async fn authenticate(&self, secret: &str) -> AppResult<Option<(AuthUser, TokenScope)>> {
        if !secret.starts_with(TOKEN_PREFIX) || secret.len() > 128 {
            return Ok(None);
        }
        let Some(owner) = repo::find_live(&self.state.db, &hash_token(secret)).await? else {
            return Ok(None);
        };
        let stale = owner.last_used_at.map_or(true, |t| {
            (Utc::now() - t).num_seconds() >= TOUCH_INTERVAL_SECS
        });
        if stale {
            repo::touch(&self.state.db, owner.token_id).await?;
        }
        let scope = TokenScope::parse(&owner.scope)
            .ok_or_else(|| AppError::internal(format!("unknown token scope {}", owner.scope)))?;
        Ok(Some((
            AuthUser {
                user_id: owner.user_id,
                // The token stands in for a session (logout is refused for tokens).
                session_id: owner.token_id,
                email: owner.email,
                display_name: owner.display_name,
                demo: owner.is_demo,
                token_scope: Some(scope),
            },
            scope,
        )))
    }
}
