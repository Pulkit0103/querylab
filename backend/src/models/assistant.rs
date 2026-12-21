//! Requests and answers of the AI SQL assistant.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    errors::AppError,
    utils::validation::{Validate, Validator},
};

/// SQL sent to the model: enough for real queries, small enough for a prompt.
pub const MAX_ASSISTANT_SQL_BYTES: usize = 50 * 1024;
const MAX_ERROR_TEXT: usize = 4000;

#[derive(Debug, Deserialize)]
pub struct ExplainRequest {
    pub connection_id: Uuid,
    pub sql: String,
}

impl Validate for ExplainRequest {
    fn validate(&self) -> Result<(), AppError> {
        Validator::new()
            .check(!self.sql.trim().is_empty(), "sql", "is required")
            .check(
                self.sql.len() <= MAX_ASSISTANT_SQL_BYTES,
                "sql",
                "must be at most 50 KB for the assistant",
            )
            .finish()
    }
}

/// The error PostgreSQL reported for the statement.
#[derive(Debug, Clone, Deserialize)]
pub struct SqlFailure {
    pub message: String,
    #[serde(default)]
    pub sqlstate: Option<String>,
    /// 1-based character offset into the SQL.
    #[serde(default)]
    pub position: Option<u32>,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub hint: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FixRequest {
    pub connection_id: Uuid,
    pub sql: String,
    pub error: SqlFailure,
}

impl Validate for FixRequest {
    fn validate(&self) -> Result<(), AppError> {
        let e = &self.error;
        Validator::new()
            .check(!self.sql.trim().is_empty(), "sql", "is required")
            .check(
                self.sql.len() <= MAX_ASSISTANT_SQL_BYTES,
                "sql",
                "must be at most 50 KB for the assistant",
            )
            .length("error.message", e.message.trim(), 1, MAX_ERROR_TEXT)
            .check(
                e.sqlstate
                    .as_deref()
                    .is_none_or(|s| s.len() == 5 && s.chars().all(|c| c.is_ascii_alphanumeric())),
                "error.sqlstate",
                "must be a five-character SQLSTATE",
            )
            .check(
                e.detail
                    .as_deref()
                    .is_none_or(|d| d.len() <= MAX_ERROR_TEXT),
                "error.detail",
                "is too long",
            )
            .check(
                e.hint.as_deref().is_none_or(|h| h.len() <= MAX_ERROR_TEXT),
                "error.hint",
                "is too long",
            )
            .finish()
    }
}

/// What the model submits through the `submit_answer` tool.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Answer {
    /// Suggested SQL; empty when the action suggests none (Explain).
    pub sql: String,
    /// Markdown.
    pub explanation: String,
    pub assumptions: Vec<String>,
    pub warnings: Vec<String>,
    /// The model's view; the server also checks the statement itself.
    pub changes_data: bool,
}

const MAX_ANSWER_SQL: usize = 100 * 1024;
const MAX_EXPLANATION: usize = 20_000;
const MAX_NOTES: usize = 20;
const MAX_NOTE: usize = 1000;

impl Answer {
    /// Checks the model's answer; the message goes back to the model once.
    pub fn check(&self) -> Result<(), String> {
        if self.explanation.trim().is_empty() {
            return Err("`explanation` must not be empty.".into());
        }
        if self.explanation.len() > MAX_EXPLANATION {
            return Err("`explanation` is too long; keep it under 3,000 words.".into());
        }
        if self.sql.len() > MAX_ANSWER_SQL {
            return Err("`sql` is too long.".into());
        }
        for (field, notes) in [
            ("assumptions", &self.assumptions),
            ("warnings", &self.warnings),
        ] {
            if notes.len() > MAX_NOTES || notes.iter().any(|n| n.len() > MAX_NOTE) {
                return Err(format!(
                    "`{field}` must have at most {MAX_NOTES} short items."
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct TokenUsage {
    pub input_tokens: i64,
    pub output_tokens: i64,
}

/// The assistant's reply to Explain or Fix.
#[derive(Debug, Clone, Serialize)]
pub struct AssistantReply {
    pub action: &'static str,
    #[serde(flatten)]
    pub answer: Answer,
    pub provider: &'static str,
    pub model: String,
    pub usage: TokenUsage,
}

/// A workspace's assistant settings, as members see them.
#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceAssistant {
    /// The member can use the assistant in this workspace now.
    pub available: bool,
    /// Why it is not available, in plain words.
    pub unavailable_reason: Option<String>,
    /// The workspace switch (admins change it).
    pub enabled: bool,
    pub sample_values: bool,
    /// The deployment allows the sample-values switch at all.
    pub sample_values_allowed: bool,
    pub can_manage: bool,
    pub provider: &'static str,
    pub tier: &'static str,
    pub model: String,
    pub data_notice: &'static str,
}

#[derive(Debug, Deserialize)]
pub struct UpdateWorkspaceAssistant {
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub sample_values: Option<bool>,
}

impl Validate for UpdateWorkspaceAssistant {
    fn validate(&self) -> Result<(), AppError> {
        Validator::new()
            .check(
                self.enabled.is_some() || self.sample_values.is_some(),
                "enabled",
                "nothing to change",
            )
            .finish()
    }
}

/// A workspace's usage this month against its budget.
#[derive(Debug, Clone, Serialize)]
pub struct AssistantUsage {
    pub workspace_id: Uuid,
    pub month_start: DateTime<Utc>,
    pub tokens_used: i64,
    pub requests: i64,
    /// Tokens per month; 0 means no limit.
    pub monthly_budget: i64,
    pub percent_used: f64,
    /// At 80% of the budget or more.
    pub warning: bool,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn answer() -> Answer {
        Answer {
            sql: "select 1".into(),
            explanation: "Returns one.".into(),
            assumptions: vec![],
            warnings: vec![],
            changes_data: false,
        }
    }

    #[test]
    fn answers_are_checked() {
        assert!(answer().check().is_ok());
        let mut a = answer();
        a.explanation = "  ".into();
        assert!(a.check().is_err());
        let mut a = answer();
        a.warnings = vec!["x".into(); 21];
        assert!(a.check().is_err());
        // Missing fields fail to parse; the model is told so.
        assert!(serde_json::from_value::<Answer>(json!({ "sql": "x" })).is_err());
    }

    #[test]
    fn fix_requests_are_validated() {
        let ok: FixRequest = serde_json::from_value(json!({
            "connection_id": Uuid::nil(),
            "sql": "selec 1",
            "error": { "message": "syntax error at or near \"selec\"", "sqlstate": "42601", "position": 1 }
        }))
        .unwrap();
        assert!(ok.validate().is_ok());
        let bad: FixRequest = serde_json::from_value(json!({
            "connection_id": Uuid::nil(),
            "sql": " ",
            "error": { "message": "", "sqlstate": "bad" }
        }))
        .unwrap();
        assert!(bad.validate().is_err());
        let big = ExplainRequest {
            connection_id: Uuid::nil(),
            sql: "x".repeat(MAX_ASSISTANT_SQL_BYTES + 1),
        };
        assert!(big.validate().is_err());
    }
}
