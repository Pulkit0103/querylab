//! Dashboards: charts of saved queries, shared in a workspace.
//!
//! Members (any role) view dashboards and run their widgets; editors and
//! higher change them. A widget always runs read-only, as the viewer, on the
//! saved query's connection — so it needs the viewer's access to that
//! connection like any other execution, and can never change data.

use serde_json::json;
use uuid::Uuid;

use crate::{
    database::{dashboards as repo, library as library_repo},
    errors::{AppError, AppResult},
    models::{
        dashboards::{
            Dashboard, DashboardDetail, DashboardRequest, LayoutRequest, UpdateDashboard,
            UpdateWidget, Widget, WidgetRequest, MAX_DASHBOARDS_PER_WORKSPACE,
            MAX_WIDGETS_PER_DASHBOARD, WIDGET_MAX_ROWS,
        },
        query::{ExecuteRequest, QueryResult},
        workspaces::Role,
    },
    services::{
        audit::{self, AuditEvent},
        auth::AuthUser,
        authz, execution,
    },
    state::AppState,
};

pub struct DashboardService<'a> {
    state: &'a AppState,
}

impl<'a> DashboardService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    /// The dashboard and the caller's role in its workspace (404 for
    /// non-members, so ids cannot be probed).
    async fn load(&self, user_id: Uuid, id: Uuid) -> AppResult<(Dashboard, Role)> {
        let dashboard = repo::get(&self.state.db, id)
            .await?
            .ok_or(AppError::NotFound("dashboard"))?;
        let (role, _) = authz::workspace_role(self.state, user_id, dashboard.workspace_id)
            .await
            .map_err(|_| AppError::NotFound("dashboard"))?;
        Ok((dashboard, role))
    }

    async fn load_for_edit(&self, user_id: Uuid, id: Uuid) -> AppResult<Dashboard> {
        let (dashboard, role) = self.load(user_id, id).await?;
        if role < Role::Editor {
            return Err(AppError::Forbidden(
                "Viewers can look at dashboards but not change them.".into(),
            ));
        }
        Ok(dashboard)
    }

    pub async fn list(
        &self,
        user_id: Uuid,
        workspace_id: Option<Uuid>,
    ) -> AppResult<Vec<Dashboard>> {
        let workspace_id = authz::resolve_workspace(self.state, user_id, workspace_id).await?;
        Ok(repo::list(&self.state.db, workspace_id).await?)
    }

    pub async fn get(&self, user_id: Uuid, id: Uuid) -> AppResult<DashboardDetail> {
        let (dashboard, role) = self.load(user_id, id).await?;
        let widgets = repo::widgets(&self.state.db, id).await?;
        Ok(DashboardDetail {
            dashboard,
            widgets,
            can_edit: role >= Role::Editor,
        })
    }

    pub async fn create(
        &self,
        user_id: Uuid,
        req: &DashboardRequest,
    ) -> AppResult<DashboardDetail> {
        let db = &self.state.db;
        let workspace_id = authz::resolve_workspace(self.state, user_id, req.workspace_id).await?;
        authz::require_role(self.state, user_id, workspace_id, Role::Editor).await?;
        if repo::count(db, workspace_id).await? >= MAX_DASHBOARDS_PER_WORKSPACE {
            return Err(AppError::Conflict(format!(
                "a workspace can have at most {MAX_DASHBOARDS_PER_WORKSPACE} dashboards"
            )));
        }
        let id = repo::insert(
            db,
            workspace_id,
            user_id,
            req.name.trim(),
            req.description
                .as_deref()
                .map(str::trim)
                .filter(|d| !d.is_empty()),
            req.refresh_seconds,
        )
        .await?;
        audit::record(
            db,
            AuditEvent::new(Some(user_id), "dashboard.created")
                .workspace(Some(workspace_id))
                .target("dashboard", id),
        )
        .await;
        self.get(user_id, id).await
    }

    pub async fn update(
        &self,
        user_id: Uuid,
        id: Uuid,
        req: &UpdateDashboard,
    ) -> AppResult<DashboardDetail> {
        let current = self.load_for_edit(user_id, id).await?;
        let name = req.name.as_deref().map(str::trim).unwrap_or(&current.name);
        let description = match &req.description {
            Some(d) => d.as_deref().map(str::trim).filter(|d| !d.is_empty()),
            None => current.description.as_deref(),
        };
        let refresh = req.refresh_seconds.unwrap_or(current.refresh_seconds);
        repo::update(&self.state.db, id, name, description, refresh).await?;
        self.get(user_id, id).await
    }

    pub async fn delete(&self, user_id: Uuid, id: Uuid) -> AppResult<()> {
        let dashboard = self.load_for_edit(user_id, id).await?;
        repo::delete(&self.state.db, id).await?;
        audit::record(
            &self.state.db,
            AuditEvent::new(Some(user_id), "dashboard.deleted")
                .workspace(Some(dashboard.workspace_id))
                .target("dashboard", id),
        )
        .await;
        Ok(())
    }

    pub async fn add_widget(
        &self,
        user_id: Uuid,
        dashboard_id: Uuid,
        req: &WidgetRequest,
    ) -> AppResult<Widget> {
        let db = &self.state.db;
        let dashboard = self.load_for_edit(user_id, dashboard_id).await?;
        // The query must belong to the dashboard's workspace.
        library_repo::get_saved(db, dashboard.workspace_id, req.saved_query_id)
            .await?
            .ok_or(AppError::NotFound("saved query"))?;
        if repo::widget_count(db, dashboard_id).await? >= MAX_WIDGETS_PER_DASHBOARD {
            return Err(AppError::Conflict(format!(
                "a dashboard can have at most {MAX_WIDGETS_PER_DASHBOARD} widgets"
            )));
        }
        let id = repo::insert_widget(
            db,
            &repo::NewWidget {
                dashboard_id,
                saved_query_id: req.saved_query_id,
                title: req.title.trim(),
                chart: &req.chart,
                width: req.width.unwrap_or(2),
                height: req.height.unwrap_or(2),
            },
        )
        .await?;
        repo::touch(db, dashboard_id).await?;
        repo::widget(db, dashboard_id, id)
            .await?
            .ok_or(AppError::NotFound("widget"))
    }

    pub async fn update_widget(
        &self,
        user_id: Uuid,
        dashboard_id: Uuid,
        id: Uuid,
        req: &UpdateWidget,
    ) -> AppResult<Widget> {
        let db = &self.state.db;
        self.load_for_edit(user_id, dashboard_id).await?;
        let current = repo::widget(db, dashboard_id, id)
            .await?
            .ok_or(AppError::NotFound("widget"))?;
        repo::update_widget(
            db,
            id,
            req.title
                .as_deref()
                .map(str::trim)
                .unwrap_or(&current.title),
            req.chart.as_ref().unwrap_or(&current.chart),
            req.width.unwrap_or(current.width),
            req.height.unwrap_or(current.height),
        )
        .await?;
        repo::touch(db, dashboard_id).await?;
        repo::widget(db, dashboard_id, id)
            .await?
            .ok_or(AppError::NotFound("widget"))
    }

    pub async fn delete_widget(
        &self,
        user_id: Uuid,
        dashboard_id: Uuid,
        id: Uuid,
    ) -> AppResult<()> {
        self.load_for_edit(user_id, dashboard_id).await?;
        if repo::delete_widget(&self.state.db, dashboard_id, id).await? == 0 {
            return Err(AppError::NotFound("widget"));
        }
        repo::touch(&self.state.db, dashboard_id).await?;
        Ok(())
    }

    pub async fn reorder(
        &self,
        user_id: Uuid,
        dashboard_id: Uuid,
        req: &LayoutRequest,
    ) -> AppResult<DashboardDetail> {
        self.load_for_edit(user_id, dashboard_id).await?;
        repo::reorder(&self.state.db, dashboard_id, &req.widgets).await?;
        repo::touch(&self.state.db, dashboard_id).await?;
        self.get(user_id, dashboard_id).await
    }

    /// Runs a widget's saved query read-only and returns its result.
    pub async fn run_widget(
        &self,
        user: &AuthUser,
        dashboard_id: Uuid,
        id: Uuid,
    ) -> AppResult<QueryResult> {
        let db = &self.state.db;
        self.load(user.user_id, dashboard_id).await?;
        let widget = repo::widget(db, dashboard_id, id)
            .await?
            .ok_or(AppError::NotFound("widget"))?;
        let connection_id = widget.connection_id.ok_or_else(|| {
            AppError::BadRequest(
                "the saved query has no connection; open it in the editor and save it with one"
                    .into(),
            )
        })?;
        let sql = repo::widget_sql(db, id)
            .await?
            .ok_or(AppError::NotFound("widget"))?;
        let req = ExecuteRequest {
            connection_id,
            query: sql,
            max_rows: Some(WIDGET_MAX_ROWS),
            timeout_secs: None,
            execution_id: None,
        };
        let outcome = execution::execute_read_only(self.state, user, &req).await;
        let detail = match &outcome {
            Ok(r) => json!({
                "status": "success",
                "rows": r.row_count,
                "duration_ms": r.execution_time_ms,
                "dashboard_id": dashboard_id,
                "widget_id": id,
            }),
            Err(e) => json!({ "status": e.code(), "dashboard_id": dashboard_id, "widget_id": id }),
        };
        audit::record(
            db,
            AuditEvent::new(Some(user.user_id), "query.executed")
                .connection(connection_id)
                .detail(detail)
                .sql(&req.query),
        )
        .await;
        outcome
    }
}
