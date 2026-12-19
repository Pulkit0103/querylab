//! Scheduled queries: timing, alert conditions and delivery payloads.

use chrono::{DateTime, Datelike, Duration, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    errors::AppError,
    utils::validation::{Validate, Validator},
};

pub const MAX_SCHEDULES_PER_WORKSPACE: i64 = 50;
/// Rows a scheduled run fetches; payloads carry fewer.
pub const RUN_MAX_ROWS: u32 = 1000;
/// Rows included in a webhook payload.
pub const WEBHOOK_ROWS: usize = 100;
/// Rows shown in a Slack message.
pub const SLACK_ROWS: usize = 10;
/// Failures in a row before a schedule turns itself off.
pub const MAX_CONSECUTIVE_FAILURES: i32 = 10;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Frequency {
    Hourly,
    Daily,
    Weekly,
}

impl Frequency {
    pub fn as_str(self) -> &'static str {
        match self {
            Frequency::Hourly => "hourly",
            Frequency::Daily => "daily",
            Frequency::Weekly => "weekly",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "hourly" => Some(Frequency::Hourly),
            "daily" => Some(Frequency::Daily),
            "weekly" => Some(Frequency::Weekly),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    /// Send every result.
    Always,
    /// Only when the query returns rows.
    Rows,
    /// Only when it returns none.
    NoRows,
    /// Only when the first value is above the threshold.
    ValueAbove,
    /// Only when the first value is below the threshold.
    ValueBelow,
}

impl Condition {
    pub fn as_str(self) -> &'static str {
        match self {
            Condition::Always => "always",
            Condition::Rows => "rows",
            Condition::NoRows => "no_rows",
            Condition::ValueAbove => "value_above",
            Condition::ValueBelow => "value_below",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "always" => Some(Condition::Always),
            "rows" => Some(Condition::Rows),
            "no_rows" => Some(Condition::NoRows),
            "value_above" => Some(Condition::ValueAbove),
            "value_below" => Some(Condition::ValueBelow),
            _ => None,
        }
    }
    pub fn needs_threshold(self) -> bool {
        matches!(self, Condition::ValueAbove | Condition::ValueBelow)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Destination {
    Slack,
    Webhook,
}

impl Destination {
    pub fn as_str(self) -> &'static str {
        match self {
            Destination::Slack => "slack",
            Destination::Webhook => "webhook",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "slack" => Some(Destination::Slack),
            "webhook" => Some(Destination::Webhook),
            _ => None,
        }
    }
}

/// When a schedule next runs, strictly after `after` (UTC).
pub fn next_run(
    freq: Frequency,
    minute: u32,
    hour: u32,
    weekday: u32,
    after: DateTime<Utc>,
) -> DateTime<Utc> {
    let at = |day: DateTime<Utc>, h: u32| {
        Utc.with_ymd_and_hms(day.year(), day.month(), day.day(), h, minute, 0)
            .single()
            .expect("valid UTC time")
    };
    match freq {
        Frequency::Hourly => {
            let this_hour = at(after, after.hour());
            if this_hour > after {
                this_hour
            } else {
                this_hour + Duration::hours(1)
            }
        }
        Frequency::Daily => {
            let today = at(after, hour);
            if today > after {
                today
            } else {
                today + Duration::days(1)
            }
        }
        Frequency::Weekly => {
            let today = at(after, hour);
            let days_ahead = (weekday + 7 - after.weekday().num_days_from_monday()) % 7;
            let candidate = today + Duration::days(days_ahead.into());
            if candidate > after {
                candidate
            } else {
                candidate + Duration::days(7)
            }
        }
    }
}

/// The first row's first numeric value (numbers arrive as JSON numbers or,
/// for `numeric`, as text).
pub fn first_number(rows: &[Vec<Value>]) -> Option<f64> {
    rows.first()?.iter().find_map(|v| match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|f| f.is_finite()),
        _ => None,
    })
}

/// Whether a result should be delivered.
pub fn condition_matches(cond: Condition, threshold: Option<f64>, rows: &[Vec<Value>]) -> bool {
    match cond {
        Condition::Always => true,
        Condition::Rows => !rows.is_empty(),
        Condition::NoRows => rows.is_empty(),
        Condition::ValueAbove => {
            matches!((first_number(rows), threshold), (Some(v), Some(t)) if v > t)
        }
        Condition::ValueBelow => {
            matches!((first_number(rows), threshold), (Some(v), Some(t)) if v < t)
        }
    }
}

pub struct RunSummary<'a> {
    pub schedule: &'a str,
    pub query: &'a str,
    pub columns: &'a [String],
    pub rows: &'a [Vec<Value>],
    pub row_count: usize,
    pub truncated: bool,
    pub ran_at: DateTime<Utc>,
    pub condition: Condition,
}

fn cell(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// A Slack incoming-webhook message: summary and the first rows as text.
pub fn slack_payload(s: &RunSummary<'_>) -> Value {
    let mut table = s.columns.join(" | ");
    for row in s.rows.iter().take(SLACK_ROWS) {
        table.push('\n');
        let line: Vec<String> = row
            .iter()
            .map(|v| {
                let text = cell(v);
                if text.chars().count() > 40 {
                    format!("{}…", text.chars().take(39).collect::<String>())
                } else {
                    text
                }
            })
            .collect();
        table.push_str(&line.join(" | "));
    }
    let more = if s.row_count > SLACK_ROWS {
        format!("\n…and {} more rows", s.row_count - SLACK_ROWS)
    } else {
        String::new()
    };
    let headline = format!(
        "*{}* — “{}” returned {} {}{}",
        s.schedule,
        s.query,
        s.row_count,
        if s.row_count == 1 { "row" } else { "rows" },
        if s.truncated { " (limit reached)" } else { "" },
    );
    let body = if s.columns.is_empty() {
        headline.clone()
    } else {
        format!("{headline}\n```{table}{more}```")
    };
    json!({ "text": body })
}

/// A generic webhook body: the schedule, the query and the result.
pub fn webhook_payload(s: &RunSummary<'_>) -> Value {
    json!({
        "event": "schedule.result",
        "schedule": s.schedule,
        "query": s.query,
        "ran_at": s.ran_at,
        "condition": s.condition.as_str(),
        "row_count": s.row_count,
        "truncated": s.truncated || s.row_count > WEBHOOK_ROWS,
        "columns": s.columns,
        "rows": s.rows.iter().take(WEBHOOK_ROWS).collect::<Vec<_>>(),
    })
}

// -- API ------------------------------------------------------------------------

/// A schedule as members see it (the destination URL is never returned).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Schedule {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub saved_query_id: Uuid,
    pub query_name: String,
    pub created_by: Uuid,
    pub created_by_name: Option<String>,
    pub name: String,
    pub frequency: String,
    pub minute: i16,
    pub hour: i16,
    pub weekday: i16,
    pub condition: String,
    pub threshold: Option<f64>,
    pub destination: String,
    pub destination_host: String,
    pub enabled: bool,
    pub next_run_at: DateTime<Utc>,
    pub last_run_at: Option<DateTime<Utc>>,
    pub last_status: Option<String>,
    pub consecutive_failures: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ScheduleRun {
    pub id: Uuid,
    pub schedule_id: Uuid,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub status: String,
    pub manual: bool,
    pub row_count: Option<i32>,
    pub duration_ms: Option<i32>,
    pub error: Option<String>,
}

fn check_timing(v: &mut Validator, minute: Option<i16>, hour: Option<i16>, weekday: Option<i16>) {
    if let Some(m) = minute {
        v.check((0..=59).contains(&m), "minute", "must be 0 to 59");
    }
    if let Some(h) = hour {
        v.check((0..=23).contains(&h), "hour", "must be 0 to 23");
    }
    if let Some(d) = weekday {
        v.check(
            (0..=6).contains(&d),
            "weekday",
            "must be 0 (Monday) to 6 (Sunday)",
        );
    }
}

fn check_url(v: &mut Validator, url: &str) {
    v.length("destination_url", url, 10, 2000);
    v.check(
        url.starts_with("https://") || url.starts_with("http://"),
        "destination_url",
        "must be an http(s) URL",
    );
}

#[derive(Debug, Deserialize)]
pub struct ScheduleRequest {
    pub saved_query_id: Uuid,
    pub name: String,
    pub frequency: Frequency,
    #[serde(default)]
    pub minute: Option<i16>,
    #[serde(default)]
    pub hour: Option<i16>,
    #[serde(default)]
    pub weekday: Option<i16>,
    #[serde(default = "always")]
    pub condition: Condition,
    #[serde(default)]
    pub threshold: Option<f64>,
    pub destination: Destination,
    pub destination_url: String,
    #[serde(default = "enabled")]
    pub enabled: bool,
}

fn always() -> Condition {
    Condition::Always
}
fn enabled() -> bool {
    true
}

impl Validate for ScheduleRequest {
    fn validate(&self) -> Result<(), AppError> {
        let mut v = Validator::new();
        v.length("name", self.name.trim(), 1, 200);
        check_timing(&mut v, self.minute, self.hour, self.weekday);
        v.check(
            !self.condition.needs_threshold() || self.threshold.is_some_and(f64::is_finite),
            "threshold",
            "is required for this condition",
        );
        check_url(&mut v, self.destination_url.trim());
        v.finish()
    }
}

/// Partial update; `destination_url` keeps the current one when absent.
#[derive(Debug, Deserialize)]
pub struct UpdateSchedule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub frequency: Option<Frequency>,
    #[serde(default)]
    pub minute: Option<i16>,
    #[serde(default)]
    pub hour: Option<i16>,
    #[serde(default)]
    pub weekday: Option<i16>,
    #[serde(default)]
    pub condition: Option<Condition>,
    #[serde(default, deserialize_with = "crate::utils::validation::double_option")]
    pub threshold: Option<Option<f64>>,
    #[serde(default)]
    pub destination: Option<Destination>,
    #[serde(default)]
    pub destination_url: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

impl Validate for UpdateSchedule {
    fn validate(&self) -> Result<(), AppError> {
        let mut v = Validator::new();
        if let Some(n) = &self.name {
            v.length("name", n.trim(), 1, 200);
        }
        check_timing(&mut v, self.minute, self.hour, self.weekday);
        if let Some(Some(t)) = self.threshold {
            v.check(t.is_finite(), "threshold", "must be a number");
        }
        if let Some(url) = &self.destination_url {
            check_url(&mut v, url.trim());
        }
        v.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn next_hourly_run() {
        assert_eq!(
            next_run(Frequency::Hourly, 15, 0, 0, t("2026-03-02T10:05:00Z")),
            t("2026-03-02T10:15:00Z")
        );
        assert_eq!(
            next_run(Frequency::Hourly, 15, 0, 0, t("2026-03-02T10:15:00Z")),
            t("2026-03-02T11:15:00Z")
        );
        assert_eq!(
            next_run(Frequency::Hourly, 0, 0, 0, t("2026-12-31T23:30:00Z")),
            t("2027-01-01T00:00:00Z")
        );
    }

    #[test]
    fn next_daily_run() {
        assert_eq!(
            next_run(Frequency::Daily, 30, 9, 0, t("2026-03-02T08:00:00Z")),
            t("2026-03-02T09:30:00Z")
        );
        assert_eq!(
            next_run(Frequency::Daily, 30, 9, 0, t("2026-03-02T09:30:00Z")),
            t("2026-03-03T09:30:00Z")
        );
        assert_eq!(
            next_run(Frequency::Daily, 0, 0, 0, t("2026-02-28T12:00:00Z")),
            t("2026-03-01T00:00:00Z")
        );
    }

    #[test]
    fn next_weekly_run() {
        // 2026-03-02 is a Monday.
        assert_eq!(
            next_run(Frequency::Weekly, 0, 9, 0, t("2026-03-02T08:00:00Z")),
            t("2026-03-02T09:00:00Z")
        );
        assert_eq!(
            next_run(Frequency::Weekly, 0, 9, 0, t("2026-03-02T09:00:00Z")),
            t("2026-03-09T09:00:00Z")
        );
        assert_eq!(
            next_run(Frequency::Weekly, 0, 9, 4, t("2026-03-02T10:00:00Z")),
            t("2026-03-06T09:00:00Z")
        );
        assert_eq!(
            next_run(Frequency::Weekly, 0, 9, 6, t("2026-03-08T10:00:00Z")),
            t("2026-03-15T09:00:00Z")
        );
    }

    #[test]
    fn conditions() {
        let rows = vec![vec![json!("total"), json!("12.5")]];
        let none: Vec<Vec<Value>> = vec![];
        assert!(condition_matches(Condition::Always, None, &none));
        assert!(condition_matches(Condition::Rows, None, &rows));
        assert!(!condition_matches(Condition::Rows, None, &none));
        assert!(condition_matches(Condition::NoRows, None, &none));
        assert!(condition_matches(Condition::ValueAbove, Some(10.0), &rows));
        assert!(!condition_matches(Condition::ValueAbove, Some(12.5), &rows));
        assert!(condition_matches(Condition::ValueBelow, Some(20.0), &rows));
        assert!(!condition_matches(Condition::ValueBelow, Some(20.0), &none));
        assert_eq!(first_number(&[vec![json!(null), json!(3)]]), Some(3.0));
    }

    #[test]
    fn payloads() {
        let columns = vec!["status".to_string(), "n".to_string()];
        let rows: Vec<Vec<Value>> = (0..12)
            .map(|i| vec![json!(format!("s{i}")), json!(i)])
            .collect();
        let s = RunSummary {
            schedule: "Daily status",
            query: "Orders",
            columns: &columns,
            rows: &rows,
            row_count: 12,
            truncated: false,
            ran_at: t("2026-03-02T09:00:00Z"),
            condition: Condition::Rows,
        };
        let slack = slack_payload(&s);
        let text = slack["text"].as_str().unwrap();
        assert!(text.contains("*Daily status*"));
        assert!(text.contains("status | n"));
        assert!(text.contains("s9 | 9"));
        assert!(!text.contains("s10 |"));
        assert!(text.contains("2 more rows"));
        let hook = webhook_payload(&s);
        assert_eq!(hook["event"], "schedule.result");
        assert_eq!(hook["rows"].as_array().unwrap().len(), 12);
        assert_eq!(hook["condition"], "rows");
    }

    #[test]
    fn requests_are_validated() {
        let bad: ScheduleRequest = serde_json::from_value(json!({
            "saved_query_id": Uuid::nil(), "name": "x", "frequency": "daily", "hour": 24,
            "condition": "value_above", "destination": "slack", "destination_url": "ftp://nope",
        }))
        .unwrap();
        let err = format!("{:?}", bad.validate().unwrap_err());
        for field in ["hour", "threshold", "destination_url"] {
            assert!(err.contains(field), "{field}: {err}");
        }
        assert!(serde_json::from_value::<ScheduleRequest>(json!({
            "saved_query_id": Uuid::nil(), "name": "x", "frequency": "minutely",
            "destination": "slack", "destination_url": "https://hooks.example.com/x",
        }))
        .is_err());
    }
}
