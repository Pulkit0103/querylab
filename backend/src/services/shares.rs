//! Read-only share links.
//!
//! A link publishes a *snapshot*: the result of a saved query, or of every
//! widget of a dashboard, captured read-only as the sharer when the link is
//! created or refreshed. People with the link never cause a query to run,
//! so a public link cannot be used to load or probe the database.
//!
//! Sharing is an editor's action; the creator and workspace admins refresh
//! or revoke a link. Tokens are random, shown once and stored as hashes.

use chrono::{Duration as ChronoDuration, Utc};
use serde_json::json;
use uuid::Uuid;

use crate::{
    database::{dashboards as dashboards_repo, library as library_repo, shares as repo},
    errors::{AppError, AppResult},
    models::{
        query::{ExecuteRequest, QueryResult},
        shares::{
            CreateShare, CreatedShare, PublicShare, ResultSnapshot, ShareKind, ShareLink, Snapshot,
            WidgetSnapshot, MAX_LINKS_PER_WORKSPACE, SNAPSHOT_MAX_BYTES, SNAPSHOT_MAX_ROWS,
        },
        workspaces::Role,
    },
    services::{
        audit::{self, AuditEvent},
        auth::{generate_token, hash_token, AuthUser},
        authz, execution,
    },
    state::AppState,
};

fn result_snapshot(r: QueryResult) -> AppResult<ResultSnapshot> {
    Ok(ResultSnapshot {
        columns: serde_json::to_value(&r.columns).map_err(AppError::internal)?,
        rows: serde_json::to_value(&r.rows).map_err(AppError::internal)?,
        row_count: r.row_count,
        truncated: r.truncated,
        execution_time_ms: r.execution_time_ms,
    })
}

pub struct ShareService<'a> {
    state: &'a AppState,
}

impl<'a> ShareService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    async fn run(&self, user: &AuthUser, connection_id: Uuid, sql: &str) -> AppResult<QueryResult> {
        let req = ExecuteRequest {
            connection_id,
            query: sql.to_string(),
            max_rows: Some(SNAPSHOT_MAX_ROWS as u32),
            timeout_secs: None,
            execution_id: None,
        };
        let outcome = execution::execute_read_only(self.state, user, &req).await;
        audit::record(
            &self.state.db,
            AuditEvent::new(Some(user.user_id), "query.executed")
                .connection(connection_id)
                .detail(match &outcome {
                    Ok(r) => json!({ "status": "success", "rows": r.row_count, "source": "share" }),
                    Err(e) => json!({ "status": e.code(), "source": "share" }),
                })
                .sql(sql),
        )
        .await;
        outcome
    }

    /// The shared object's workspace, title and a fresh snapshot of it.
    async fn capture(
        &self,
        user: &AuthUser,
        kind: ShareKind,
        target_id: Uuid,
        include_sql: bool,
    ) -> AppResult<(Uuid, String, serde_json::Value)> {
        let db = &self.state.db;
        let (workspace_id, title, snapshot) = match kind {
            ShareKind::Query => {
                let workspace_id = repo_workspace_of_query(self.state, target_id).await?;
                let query = library_repo::get_saved(db, workspace_id, target_id)
                    .await?
                    .ok_or(AppError::NotFound("saved query"))?;
                let connection_id = query.connection_id.ok_or_else(|| {
                    AppError::BadRequest("the saved query has no connection to run on".into())
                })?;
                let result = self.run(user, connection_id, &query.sql_content).await?;
                let snapshot = Snapshot::Query {
                    description: query.description.clone(),
                    sql: include_sql.then(|| query.sql_content.clone()),
                    result: result_snapshot(result)?,
                };
                (workspace_id, query.name, snapshot)
            }
            ShareKind::Dashboard => {
                let dashboard = dashboards_repo::get(db, target_id)
                    .await?
                    .ok_or(AppError::NotFound("dashboard"))?;
                let mut widgets = Vec::new();
                // One at a time: stays within the per-user concurrency limit.
                for w in dashboards_repo::widgets(db, target_id).await? {
                    let sql = dashboards_repo::widget_sql(db, w.id)
                        .await?
                        .unwrap_or_default();
                    // Database errors can name tables or roles: people with the
                    // link only learn that the chart could not be loaded.
                    let failed = || {
                        Some(
                            "This chart could not be loaded when the snapshot was taken."
                                .to_string(),
                        )
                    };
                    let (result, error) = match w.connection_id {
                        None => (None, failed()),
                        Some(c) => match self.run(user, c, &sql).await {
                            Ok(r) => (Some(result_snapshot(r)?), None),
                            Err(_) => (None, failed()),
                        },
                    };
                    widgets.push(WidgetSnapshot {
                        title: w.title,
                        chart: w.chart,
                        width: w.width,
                        height: w.height,
                        result,
                        error,
                        sql: include_sql.then_some(sql),
                    });
                }
                let snapshot = Snapshot::Dashboard {
                    description: dashboard.description.clone(),
                    widgets,
                };
                (dashboard.workspace_id, dashboard.name, snapshot)
            }
        };
        let value = serde_json::to_value(&snapshot).map_err(AppError::internal)?;
        if value.to_string().len() > SNAPSHOT_MAX_BYTES {
            return Err(AppError::BadRequest(
                "the result is too large to share; add a LIMIT or select fewer columns".into(),
            ));
        }
        Ok((workspace_id, title, value))
    }

    pub async fn create(&self, user: &AuthUser, req: &CreateShare) -> AppResult<CreatedShare> {
        let db = &self.state.db;
        // Membership first, so outsiders learn nothing (404) and viewers get 403.
        let workspace_id = match req.kind {
            ShareKind::Query => repo_workspace_of_query(self.state, req.target_id).await?,
            ShareKind::Dashboard => {
                dashboards_repo::get(db, req.target_id)
                    .await?
                    .ok_or(AppError::NotFound("dashboard"))?
                    .workspace_id
            }
        };
        authz::workspace_role(self.state, user.user_id, workspace_id)
            .await
            .map_err(|_| AppError::NotFound(target_name(req.kind)))?;
        authz::require_role(self.state, user.user_id, workspace_id, Role::Editor).await?;
        if repo::count_live(db, workspace_id).await? >= MAX_LINKS_PER_WORKSPACE {
            return Err(AppError::Conflict(format!(
                "a workspace can have at most {MAX_LINKS_PER_WORKSPACE} active share links; revoke some first"
            )));
        }

        let (_, name, snapshot) = self
            .capture(user, req.kind, req.target_id, req.include_sql)
            .await?;
        let title = req
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or(&name);
        let token = generate_token();
        let id = repo::insert(
            db,
            &repo::NewShare {
                token_hash: &hash_token(&token),
                workspace_id,
                created_by: user.user_id,
                kind: req.kind.as_str(),
                saved_query_id: (req.kind == ShareKind::Query).then_some(req.target_id),
                dashboard_id: (req.kind == ShareKind::Dashboard).then_some(req.target_id),
                title,
                include_sql: req.include_sql,
                snapshot: &snapshot,
                expires_at: req
                    .expires_in_days
                    .map(|d| Utc::now() + ChronoDuration::days(d.into())),
            },
        )
        .await?;
        audit::record(
            db,
            AuditEvent::new(Some(user.user_id), "share.created")
                .workspace(Some(workspace_id))
                .target("share_link", id)
                .detail(json!({
                    "kind": req.kind.as_str(),
                    "target_id": req.target_id,
                    "include_sql": req.include_sql,
                    "expires_in_days": req.expires_in_days,
                })),
        )
        .await;
        let link = repo::get(db, id)
            .await?
            .ok_or(AppError::NotFound("share link"))?;
        let url = format!(
            "{}/share/{}",
            self.state.config.app_base_url.trim_end_matches('/'),
            token.as_str()
        );
        Ok(CreatedShare {
            link,
            token: token.to_string(),
            url,
        })
    }

    pub async fn list(
        &self,
        user_id: Uuid,
        workspace_id: Option<Uuid>,
    ) -> AppResult<Vec<ShareLink>> {
        let workspace_id = authz::resolve_workspace(self.state, user_id, workspace_id).await?;
        Ok(repo::list(&self.state.db, workspace_id).await?)
    }

    /// The link, when the caller created it or administers its workspace.
    async fn manageable(&self, user_id: Uuid, id: Uuid) -> AppResult<ShareLink> {
        let link = repo::get(&self.state.db, id)
            .await?
            .ok_or(AppError::NotFound("share link"))?;
        let (role, _) = authz::workspace_role(self.state, user_id, link.workspace_id)
            .await
            .map_err(|_| AppError::NotFound("share link"))?;
        if link.created_by != Some(user_id) && role < Role::Admin {
            return Err(AppError::Forbidden(
                "Only the person who shared it or a workspace admin can change this link.".into(),
            ));
        }
        Ok(link)
    }

    pub async fn revoke(&self, user_id: Uuid, id: Uuid) -> AppResult<ShareLink> {
        let link = self.manageable(user_id, id).await?;
        repo::revoke(&self.state.db, id).await?;
        audit::record(
            &self.state.db,
            AuditEvent::new(Some(user_id), "share.revoked")
                .workspace(Some(link.workspace_id))
                .target("share_link", id),
        )
        .await;
        repo::get(&self.state.db, id)
            .await?
            .ok_or(AppError::NotFound("share link"))
    }

    /// Captures the shared object again, as the caller.
    pub async fn refresh(&self, user: &AuthUser, id: Uuid) -> AppResult<ShareLink> {
        let link = self.manageable(user.user_id, id).await?;
        if link.revoked_at.is_some() {
            return Err(AppError::Conflict("the link was revoked".into()));
        }
        let (kind, target) = match (link.saved_query_id, link.dashboard_id) {
            (Some(q), _) => (ShareKind::Query, q),
            (_, Some(d)) => (ShareKind::Dashboard, d),
            _ => return Err(AppError::NotFound("shared item")),
        };
        let (_, _, snapshot) = self.capture(user, kind, target, link.include_sql).await?;
        repo::replace_snapshot(&self.state.db, id, &snapshot).await?;
        audit::record(
            &self.state.db,
            AuditEvent::new(Some(user.user_id), "share.refreshed")
                .workspace(Some(link.workspace_id))
                .target("share_link", id),
        )
        .await;
        repo::get(&self.state.db, id)
            .await?
            .ok_or(AppError::NotFound("share link"))
    }

    /// Public: the snapshot behind a live token.
    pub async fn open(&self, token: &str) -> AppResult<PublicShare> {
        if token.is_empty() || token.len() > 128 {
            return Err(AppError::NotFound("share link"));
        }
        let opened = repo::open(&self.state.db, &hash_token(token))
            .await?
            .ok_or(AppError::NotFound("share link"))?;
        Ok(PublicShare {
            title: opened.title,
            snapshot: opened.snapshot,
            snapshot_at: opened.snapshot_at,
            expires_at: opened.expires_at,
        })
    }
}

fn target_name(kind: ShareKind) -> &'static str {
    match kind {
        ShareKind::Query => "saved query",
        ShareKind::Dashboard => "dashboard",
    }
}

async fn repo_workspace_of_query(state: &AppState, id: Uuid) -> AppResult<Uuid> {
    sqlx::query_scalar::<_, Uuid>("SELECT workspace_id FROM saved_queries WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::NotFound("saved query"))
}
