//! Admin console for the people who run the service.
//!
//! Only platform admins (set by an operator in the database) reach it; to
//! everyone else the routes answer like unknown routes (404). API tokens
//! never reach it. Admins cannot suspend themselves or another admin, so
//! the service cannot be locked out from inside.

use serde_json::json;
use uuid::Uuid;

use crate::{
    database::{admin as repo, sessions, users},
    errors::{AppError, AppResult},
    models::admin::{AdminSearch, AdminUser, AdminWorkspace, Overview, Page},
    services::{
        audit::{self, AuditEvent},
        auth::AuthUser,
    },
    state::AppState,
};

pub struct AdminService<'a> {
    state: &'a AppState,
}

impl<'a> AdminService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    /// Platform admins only; anyone else sees a missing route.
    async fn require_admin(&self, user: &AuthUser) -> AppResult<()> {
        let record = users::find_by_id(&self.state.db, user.user_id).await?;
        match record {
            Some(u) if u.is_platform_admin && user.token_scope.is_none() => Ok(()),
            _ => Err(AppError::NotFound("route")),
        }
    }

    pub async fn overview(&self, user: &AuthUser) -> AppResult<Overview> {
        self.require_admin(user).await?;
        Ok(repo::overview(&self.state.db).await?)
    }

    pub async fn users(&self, user: &AuthUser, q: &AdminSearch) -> AppResult<Page<AdminUser>> {
        self.require_admin(user).await?;
        let (items, total) = repo::users(&self.state.db, q.text(), q.offset()).await?;
        Ok(Page { items, total })
    }

    pub async fn workspaces(
        &self,
        user: &AuthUser,
        q: &AdminSearch,
    ) -> AppResult<Page<AdminWorkspace>> {
        self.require_admin(user).await?;
        let (items, total) = repo::workspaces(&self.state.db, q.text(), q.offset()).await?;
        Ok(Page { items, total })
    }

    pub async fn set_suspended(
        &self,
        admin: &AuthUser,
        target: Uuid,
        suspend: bool,
        reason: Option<&str>,
    ) -> AppResult<()> {
        self.require_admin(admin).await?;
        let db = &self.state.db;
        let user = users::find_by_id(db, target)
            .await?
            .ok_or(AppError::NotFound("user"))?;
        if suspend {
            if user.id == admin.user_id {
                return Err(AppError::BadRequest(
                    "you cannot suspend your own account".into(),
                ));
            }
            if user.is_platform_admin {
                return Err(AppError::BadRequest(
                    "platform admins cannot be suspended; remove the role in the database first"
                        .into(),
                ));
            }
        }
        let reason = reason.map(str::trim).filter(|r| !r.is_empty());
        repo::set_suspended(db, target, suspend, reason).await?;
        if suspend {
            // Signed-in sessions end now; tokens and schedules stop with the flag.
            sessions::delete_all_for_user(db, target).await?;
        }
        audit::record(
            db,
            AuditEvent::new(
                Some(admin.user_id),
                if suspend {
                    "admin.user_suspended"
                } else {
                    "admin.user_reinstated"
                },
            )
            .target("user", target)
            .detail(json!({ "reason": reason })),
        )
        .await;
        Ok(())
    }
}
