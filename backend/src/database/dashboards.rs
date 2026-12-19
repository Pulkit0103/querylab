//! Dashboards and their widgets.

use sqlx::{types::Json, PgPool};
use uuid::Uuid;

use crate::models::dashboards::{ChartConfig, Dashboard, Widget};

const DASHBOARD_COLUMNS: &str = "d.id, d.workspace_id, d.created_by, d.name, d.description, \
     d.refresh_seconds, d.created_at, d.updated_at, \
     (SELECT count(*) FROM dashboard_widgets w WHERE w.dashboard_id = d.id) AS widget_count";

const WIDGET_COLUMNS: &str = "w.id, w.dashboard_id, w.saved_query_id, w.title, w.chart, \
     w.position, w.width, w.height, q.name AS query_name, q.connection_id, \
     w.created_at, w.updated_at";

pub async fn list(db: &PgPool, workspace_id: Uuid) -> Result<Vec<Dashboard>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {DASHBOARD_COLUMNS} FROM dashboards d WHERE d.workspace_id = $1 \
         ORDER BY d.updated_at DESC, d.id"
    ))
    .bind(workspace_id)
    .fetch_all(db)
    .await
}

/// A dashboard by id, in any workspace (callers check membership).
pub async fn get(db: &PgPool, id: Uuid) -> Result<Option<Dashboard>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {DASHBOARD_COLUMNS} FROM dashboards d WHERE d.id = $1"
    ))
    .bind(id)
    .fetch_optional(db)
    .await
}

pub async fn count(db: &PgPool, workspace_id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM dashboards WHERE workspace_id = $1")
        .bind(workspace_id)
        .fetch_one(db)
        .await
}

pub async fn insert(
    db: &PgPool,
    workspace_id: Uuid,
    user_id: Uuid,
    name: &str,
    description: Option<&str>,
    refresh_seconds: Option<i32>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO dashboards (id, workspace_id, created_by, name, description, refresh_seconds) \
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(workspace_id)
    .bind(user_id)
    .bind(name)
    .bind(description)
    .bind(refresh_seconds)
    .fetch_one(db)
    .await
}

pub async fn update(
    db: &PgPool,
    id: Uuid,
    name: &str,
    description: Option<&str>,
    refresh_seconds: Option<i32>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE dashboards SET name = $2, description = $3, refresh_seconds = $4, updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(name)
    .bind(description)
    .bind(refresh_seconds)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn touch(db: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE dashboards SET updated_at = now() WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn delete(db: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM dashboards WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn widgets(db: &PgPool, dashboard_id: Uuid) -> Result<Vec<Widget>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {WIDGET_COLUMNS} FROM dashboard_widgets w \
         JOIN saved_queries q ON q.id = w.saved_query_id \
         WHERE w.dashboard_id = $1 ORDER BY w.position, w.created_at"
    ))
    .bind(dashboard_id)
    .fetch_all(db)
    .await
}

pub async fn widget(
    db: &PgPool,
    dashboard_id: Uuid,
    id: Uuid,
) -> Result<Option<Widget>, sqlx::Error> {
    sqlx::query_as(&format!(
        "SELECT {WIDGET_COLUMNS} FROM dashboard_widgets w \
         JOIN saved_queries q ON q.id = w.saved_query_id \
         WHERE w.dashboard_id = $1 AND w.id = $2"
    ))
    .bind(dashboard_id)
    .bind(id)
    .fetch_optional(db)
    .await
}

/// The SQL a widget runs.
pub async fn widget_sql(db: &PgPool, widget_id: Uuid) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT q.sql_content FROM dashboard_widgets w \
         JOIN saved_queries q ON q.id = w.saved_query_id WHERE w.id = $1",
    )
    .bind(widget_id)
    .fetch_optional(db)
    .await
}

pub async fn widget_count(db: &PgPool, dashboard_id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM dashboard_widgets WHERE dashboard_id = $1")
        .bind(dashboard_id)
        .fetch_one(db)
        .await
}

pub struct NewWidget<'a> {
    pub dashboard_id: Uuid,
    pub saved_query_id: Uuid,
    pub title: &'a str,
    pub chart: &'a ChartConfig,
    pub width: i16,
    pub height: i16,
}

/// Appends a widget at the end of the dashboard.
pub async fn insert_widget(db: &PgPool, w: &NewWidget<'_>) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO dashboard_widgets (id, dashboard_id, saved_query_id, title, chart, position, width, height) \
         VALUES ($1, $2, $3, $4, $5, \
                 (SELECT coalesce(max(position) + 1, 0) FROM dashboard_widgets WHERE dashboard_id = $2), \
                 $6, $7) \
         RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(w.dashboard_id)
    .bind(w.saved_query_id)
    .bind(w.title)
    .bind(Json(w.chart))
    .bind(w.width)
    .bind(w.height)
    .fetch_one(db)
    .await
}

pub async fn update_widget(
    db: &PgPool,
    id: Uuid,
    title: &str,
    chart: &ChartConfig,
    width: i16,
    height: i16,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE dashboard_widgets SET title = $2, chart = $3, width = $4, height = $5, updated_at = now() \
         WHERE id = $1",
    )
    .bind(id)
    .bind(title)
    .bind(Json(chart))
    .bind(width)
    .bind(height)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn delete_widget(db: &PgPool, dashboard_id: Uuid, id: Uuid) -> Result<u64, sqlx::Error> {
    Ok(
        sqlx::query("DELETE FROM dashboard_widgets WHERE dashboard_id = $1 AND id = $2")
            .bind(dashboard_id)
            .bind(id)
            .execute(db)
            .await?
            .rows_affected(),
    )
}

/// Positions follow `order`; widgets not listed keep theirs after them.
pub async fn reorder(db: &PgPool, dashboard_id: Uuid, order: &[Uuid]) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE dashboard_widgets w SET position = o.n - 1 \
         FROM unnest($2::uuid[]) WITH ORDINALITY AS o(id, n) \
         WHERE w.dashboard_id = $1 AND w.id = o.id",
    )
    .bind(dashboard_id)
    .bind(order)
    .execute(db)
    .await?;
    Ok(())
}
