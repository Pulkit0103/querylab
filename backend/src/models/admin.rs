//! Admin console: platform usage, accounts and workspaces.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    errors::AppError,
    utils::validation::{Validate, Validator},
};

pub const PAGE_SIZE: i64 = 50;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Overview {
    pub users: i64,
    pub users_new_7d: i64,
    pub active_users_7d: i64,
    pub active_users_30d: i64,
    pub suspended_users: i64,
    pub workspaces: i64,
    pub team_workspaces: i64,
    pub connections: i64,
    pub queries_24h: i64,
    pub queries_7d: i64,
    pub failed_queries_7d: i64,
    pub saved_queries: i64,
    pub dashboards: i64,
    pub schedules: i64,
    pub active_share_links: i64,
    pub api_tokens: i64,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AdminUser {
    pub id: Uuid,
    pub email: String,
    pub display_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_active_at: Option<DateTime<Utc>>,
    pub two_factor: bool,
    pub is_demo: bool,
    pub is_platform_admin: bool,
    pub suspended_at: Option<DateTime<Utc>>,
    pub suspended_reason: Option<String>,
    pub workspaces: i64,
    pub queries_30d: i64,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AdminWorkspace {
    pub id: Uuid,
    pub name: String,
    pub personal: bool,
    pub created_at: DateTime<Utc>,
    pub owner_email: Option<String>,
    pub members: i64,
    pub connections: i64,
    pub dashboards: i64,
}

#[derive(Debug, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
}

#[derive(Debug, Deserialize, Default)]
pub struct AdminSearch {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub offset: Option<i64>,
}

impl AdminSearch {
    pub fn text(&self) -> &str {
        self.q.as_deref().map(str::trim).unwrap_or("")
    }
    pub fn offset(&self) -> i64 {
        self.offset.unwrap_or(0).clamp(0, 1_000_000)
    }
}

#[derive(Debug, Deserialize)]
pub struct SuspendRequest {
    #[serde(default)]
    pub reason: Option<String>,
}

impl Validate for SuspendRequest {
    fn validate(&self) -> Result<(), AppError> {
        let mut v = Validator::new();
        if let Some(r) = &self.reason {
            v.length("reason", r, 0, 500);
        }
        v.finish()
    }
}
