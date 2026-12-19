//! Charts and dashboards.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    errors::AppError,
    utils::validation::{Validate, Validator},
};

pub const MAX_DASHBOARDS_PER_WORKSPACE: i64 = 100;
pub const MAX_WIDGETS_PER_DASHBOARD: i64 = 24;
/// Rows a widget's query may return; charts never need more.
pub const WIDGET_MAX_ROWS: u32 = 5000;
/// Series a chart may plot.
pub const MAX_SERIES: usize = 8;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ChartKind {
    Bar,
    Line,
    Area,
    Pie,
    /// One big number (a KPI).
    Number,
    Table,
}

/// How a result is drawn. Column names refer to the query's result.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChartConfig {
    pub kind: ChartKind,
    /// Category or time column (bar, line, area, pie).
    #[serde(default)]
    pub x: Option<String>,
    /// Value columns.
    #[serde(default)]
    pub y: Vec<String>,
    #[serde(default)]
    pub stacked: bool,
    /// Horizontal bars.
    #[serde(default)]
    pub horizontal: bool,
}

impl ChartConfig {
    pub fn check(&self, v: &mut Validator) {
        v.check(self.y.len() <= MAX_SERIES, "chart.y", "at most 8 series");
        for column in self.x.iter().chain(self.y.iter()) {
            v.length("chart", column, 1, 128);
        }
        match self.kind {
            ChartKind::Bar | ChartKind::Line | ChartKind::Area => {
                v.check(self.x.is_some(), "chart.x", "choose a category column");
                v.check(
                    !self.y.is_empty(),
                    "chart.y",
                    "choose at least one value column",
                );
            }
            ChartKind::Pie => {
                v.check(self.x.is_some(), "chart.x", "choose a category column");
                v.check(self.y.len() == 1, "chart.y", "choose one value column");
            }
            ChartKind::Number => {
                v.check(self.y.len() == 1, "chart.y", "choose one value column");
            }
            ChartKind::Table => {}
        }
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Dashboard {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub created_by: Option<Uuid>,
    pub name: String,
    pub description: Option<String>,
    pub refresh_seconds: Option<i32>,
    pub widget_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Widget {
    pub id: Uuid,
    pub dashboard_id: Uuid,
    pub saved_query_id: Uuid,
    pub title: String,
    #[sqlx(json)]
    pub chart: ChartConfig,
    pub position: i32,
    pub width: i16,
    pub height: i16,
    /// The saved query's name and connection, for display and "open".
    pub query_name: String,
    pub connection_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct DashboardDetail {
    #[serde(flatten)]
    pub dashboard: Dashboard,
    pub widgets: Vec<Widget>,
    /// Whether the caller may change the dashboard (editor or higher).
    pub can_edit: bool,
}

fn check_dashboard_fields(
    v: &mut Validator,
    name: Option<&str>,
    description: Option<&str>,
    refresh: Option<i32>,
) {
    if let Some(name) = name {
        v.length("name", name.trim(), 1, 200);
    }
    if let Some(d) = description {
        v.length("description", d, 0, 2000);
    }
    if let Some(r) = refresh {
        v.check(
            (60..=86_400).contains(&r),
            "refresh_seconds",
            "must be between 60 and 86400",
        );
    }
}

#[derive(Debug, Deserialize)]
pub struct DashboardRequest {
    #[serde(default)]
    pub workspace_id: Option<Uuid>,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub refresh_seconds: Option<i32>,
}

impl Validate for DashboardRequest {
    fn validate(&self) -> Result<(), AppError> {
        let mut v = Validator::new();
        check_dashboard_fields(
            &mut v,
            Some(&self.name),
            self.description.as_deref(),
            self.refresh_seconds,
        );
        v.finish()
    }
}

/// Partial update; `refresh_seconds: null` turns auto-refresh off.
#[derive(Debug, Deserialize)]
pub struct UpdateDashboard {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "crate::utils::validation::double_option")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::utils::validation::double_option")]
    pub refresh_seconds: Option<Option<i32>>,
}

impl Validate for UpdateDashboard {
    fn validate(&self) -> Result<(), AppError> {
        let mut v = Validator::new();
        check_dashboard_fields(
            &mut v,
            self.name.as_deref(),
            self.description.as_ref().and_then(|d| d.as_deref()),
            self.refresh_seconds.flatten(),
        );
        v.finish()
    }
}

fn check_size(v: &mut Validator, field: &str, value: Option<i16>) {
    if let Some(n) = value {
        v.check((1..=4).contains(&n), field, "must be 1 to 4");
    }
}

#[derive(Debug, Deserialize)]
pub struct WidgetRequest {
    pub saved_query_id: Uuid,
    pub title: String,
    pub chart: ChartConfig,
    #[serde(default)]
    pub width: Option<i16>,
    #[serde(default)]
    pub height: Option<i16>,
}

impl Validate for WidgetRequest {
    fn validate(&self) -> Result<(), AppError> {
        let mut v = Validator::new();
        v.length("title", self.title.trim(), 1, 200);
        self.chart.check(&mut v);
        check_size(&mut v, "width", self.width);
        check_size(&mut v, "height", self.height);
        v.finish()
    }
}

#[derive(Debug, Deserialize)]
pub struct UpdateWidget {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub chart: Option<ChartConfig>,
    #[serde(default)]
    pub width: Option<i16>,
    #[serde(default)]
    pub height: Option<i16>,
}

impl Validate for UpdateWidget {
    fn validate(&self) -> Result<(), AppError> {
        let mut v = Validator::new();
        if let Some(t) = &self.title {
            v.length("title", t.trim(), 1, 200);
        }
        if let Some(c) = &self.chart {
            c.check(&mut v);
        }
        check_size(&mut v, "width", self.width);
        check_size(&mut v, "height", self.height);
        v.finish()
    }
}

/// The widgets of a dashboard in their new order.
#[derive(Debug, Deserialize)]
pub struct LayoutRequest {
    pub widgets: Vec<Uuid>,
}

impl Validate for LayoutRequest {
    fn validate(&self) -> Result<(), AppError> {
        let mut v = Validator::new();
        v.check(
            self.widgets.len() <= MAX_WIDGETS_PER_DASHBOARD as usize,
            "widgets",
            "too many widgets",
        );
        let unique: std::collections::HashSet<_> = self.widgets.iter().collect();
        v.check(
            unique.len() == self.widgets.len(),
            "widgets",
            "must not repeat",
        );
        v.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(kind: ChartKind, x: Option<&str>, y: &[&str]) -> ChartConfig {
        ChartConfig {
            kind,
            x: x.map(str::to_string),
            y: y.iter().map(|s| s.to_string()).collect(),
            stacked: false,
            horizontal: false,
        }
    }

    fn valid(c: &ChartConfig) -> bool {
        let mut v = Validator::new();
        c.check(&mut v);
        v.finish().is_ok()
    }

    #[test]
    fn charts_need_the_right_columns() {
        assert!(valid(&chart(
            ChartKind::Bar,
            Some("month"),
            &["revenue", "orders"]
        )));
        assert!(!valid(&chart(ChartKind::Bar, None, &["revenue"])));
        assert!(!valid(&chart(ChartKind::Line, Some("month"), &[])));
        assert!(valid(&chart(ChartKind::Pie, Some("status"), &["orders"])));
        assert!(!valid(&chart(ChartKind::Pie, Some("status"), &["a", "b"])));
        assert!(valid(&chart(ChartKind::Number, None, &["total"])));
        assert!(!valid(&chart(ChartKind::Number, None, &[])));
        assert!(valid(&chart(ChartKind::Table, None, &[])));
        let many: Vec<String> = (0..9).map(|i| format!("c{i}")).collect();
        let refs: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(!valid(&chart(ChartKind::Line, Some("x"), &refs)));
    }

    #[test]
    fn chart_json_round_trips() {
        let c: ChartConfig =
            serde_json::from_str(r#"{"kind":"area","x":"day","y":["n"],"stacked":true}"#).unwrap();
        assert_eq!(c.kind, ChartKind::Area);
        assert!(c.stacked && !c.horizontal);
        assert!(serde_json::from_str::<ChartConfig>(r#"{"kind":"radar"}"#).is_err());
    }
}
