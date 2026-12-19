//! Read-only share links.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::{
    errors::AppError,
    models::dashboards::ChartConfig,
    utils::validation::{Validate, Validator},
};

/// Rows kept per result in a snapshot.
pub const SNAPSHOT_MAX_ROWS: usize = 1000;
/// Largest snapshot stored (serialized JSON).
pub const SNAPSHOT_MAX_BYTES: usize = 5 * 1024 * 1024;
/// Live links per workspace.
pub const MAX_LINKS_PER_WORKSPACE: i64 = 200;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ShareKind {
    Query,
    Dashboard,
}

impl ShareKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ShareKind::Query => "query",
            ShareKind::Dashboard => "dashboard",
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateShare {
    pub kind: ShareKind,
    /// The saved query or dashboard.
    pub target_id: Uuid,
    #[serde(default)]
    pub title: Option<String>,
    /// Show the SQL to people with the link.
    #[serde(default)]
    pub include_sql: bool,
    /// Days until the link stops working; none means it never expires.
    #[serde(default)]
    pub expires_in_days: Option<i32>,
}

impl Validate for CreateShare {
    fn validate(&self) -> Result<(), AppError> {
        let mut v = Validator::new();
        if let Some(t) = &self.title {
            v.length("title", t.trim(), 1, 200);
        }
        if let Some(d) = self.expires_in_days {
            v.check(
                (1..=365).contains(&d),
                "expires_in_days",
                "must be 1 to 365",
            );
        }
        v.finish()
    }
}

/// A link as its workspace sees it (never the token).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ShareLink {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub created_by: Option<Uuid>,
    pub created_by_name: Option<String>,
    pub kind: String,
    pub saved_query_id: Option<Uuid>,
    pub dashboard_id: Option<Uuid>,
    pub title: String,
    pub include_sql: bool,
    pub snapshot_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub view_count: i64,
    pub last_viewed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// Returned once, when the link is created.
#[derive(Debug, Serialize)]
pub struct CreatedShare {
    #[serde(flatten)]
    pub link: ShareLink,
    pub token: String,
    pub url: String,
}

/// A captured result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultSnapshot {
    pub columns: Value,
    pub rows: Value,
    pub row_count: usize,
    /// More rows existed than were captured.
    pub truncated: bool,
    pub execution_time_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetSnapshot {
    pub title: String,
    pub chart: ChartConfig,
    pub width: i16,
    pub height: i16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<ResultSnapshot>,
    /// Why the widget's query failed when the snapshot was taken.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sql: Option<String>,
}

/// What people with the link see.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Snapshot {
    Query {
        description: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        sql: Option<String>,
        result: ResultSnapshot,
    },
    Dashboard {
        description: Option<String>,
        widgets: Vec<WidgetSnapshot>,
    },
}

#[derive(Debug, Serialize)]
pub struct PublicShare {
    pub title: String,
    pub snapshot: Value,
    pub snapshot_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_requests_are_validated() {
        let ok: CreateShare = serde_json::from_value(serde_json::json!({
            "kind": "dashboard", "target_id": Uuid::nil(), "expires_in_days": 7
        }))
        .unwrap();
        assert!(ok.validate().is_ok());
        let bad: CreateShare = serde_json::from_value(serde_json::json!({
            "kind": "query", "target_id": Uuid::nil(), "expires_in_days": 0, "title": ""
        }))
        .unwrap();
        assert!(bad.validate().is_err());
        assert!(serde_json::from_value::<CreateShare>(serde_json::json!({
            "kind": "table", "target_id": Uuid::nil()
        }))
        .is_err());
    }

    #[test]
    fn snapshots_are_tagged_by_kind() {
        let s = Snapshot::Query {
            description: None,
            sql: None,
            result: ResultSnapshot {
                columns: serde_json::json!([]),
                rows: serde_json::json!([]),
                row_count: 0,
                truncated: false,
                execution_time_ms: 1,
            },
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["kind"], "query");
        assert!(v.get("sql").is_none());
    }
}
