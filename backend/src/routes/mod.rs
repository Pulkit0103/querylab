//! Route table and cross-cutting HTTP middleware.

use axum::{
    extract::DefaultBodyLimit,
    http::{header, HeaderName, HeaderValue, Method},
    routing::{get, post},
    Router,
};
use tower_http::{
    catch_panic::CatchPanicLayer,
    cors::{AllowOrigin, CorsLayer},
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    timeout::TimeoutLayer,
    trace::TraceLayer,
};

use crate::{
    handlers,
    middleware::{
        csrf, metrics,
        observability::{self, REQUEST_ID},
    },
    state::AppState,
};

/// Maximum accepted request body (SQL text is capped at 1 MiB separately).
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

pub fn build_router(state: AppState) -> Router {
    use handlers::{
        account, api_tokens, audit, auth, connections, dashboards, data, data_jobs, diagrams,
        library, migrations, monitoring, performance, query, schedules, schema, shares, workspace,
        workspaces,
    };

    let api = Router::new()
        .route("/health", get(handlers::health::health))
        .route("/version", get(handlers::version::version))
        // Authentication
        .route("/auth/register", post(auth::register))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/me", get(auth::me))
        .route("/auth/options", get(auth::options))
        .route("/auth/demo", post(auth::demo))
        .route("/auth/login/2fa", post(auth::login_two_factor))
        .route("/auth/security", get(account::security))
        .route("/auth/password", post(account::change_password))
        .route(
            "/auth/sessions",
            get(account::sessions).delete(account::revoke_other_sessions),
        )
        .route(
            "/auth/sessions/{id}",
            axum::routing::delete(account::revoke_session),
        )
        .route("/auth/2fa/enroll", post(account::totp_enroll))
        .route("/auth/2fa/verify", post(account::totp_verify))
        .route("/auth/2fa/disable", post(account::totp_disable))
        .route("/auth/2fa/recovery-codes", post(account::recovery_codes))
        .route(
            "/auth/password-reset",
            get(account::check_reset).post(account::request_reset),
        )
        .route("/auth/password-reset/confirm", post(account::confirm_reset))
        // API tokens (managed in a session; no token may call these)
        .route(
            "/api-tokens",
            get(api_tokens::list).post(api_tokens::create),
        )
        .route(
            "/api-tokens/{id}",
            axum::routing::delete(api_tokens::revoke),
        )
        .route("/openapi.json", get(handlers::openapi::openapi))
        // Admin console (platform admins; 404 for everyone else)
        .route("/admin/overview", get(handlers::admin::overview))
        .route("/admin/users", get(handlers::admin::users))
        .route("/admin/users/{id}/suspend", post(handlers::admin::suspend))
        .route(
            "/admin/users/{id}/reinstate",
            post(handlers::admin::reinstate),
        )
        .route("/admin/workspaces", get(handlers::admin::workspaces))
        // Audit log
        .route("/audit-events", get(audit::list))
        .route("/audit-events/export", get(audit::export))
        // Database connections (all require an authenticated user)
        .route(
            "/connections",
            get(connections::list).post(connections::create),
        )
        .route("/connections/test", post(connections::test_draft))
        .route(
            "/connections/{id}",
            get(connections::get)
                .put(connections::update)
                .delete(connections::delete),
        )
        .route("/connections/{id}/test", post(connections::test_saved))
        .route("/connections/{id}/duplicate", post(connections::duplicate))
        .route("/connections/{id}/grants", get(connections::grants))
        .route(
            "/connections/{id}/grants/{user_id}",
            axum::routing::put(connections::set_grant),
        )
        // Team workspaces
        .route(
            "/workspaces",
            get(workspaces::list).post(workspaces::create),
        )
        .route(
            "/workspaces/{id}",
            get(workspaces::get)
                .put(workspaces::rename)
                .delete(workspaces::delete),
        )
        .route("/workspaces/{id}/members", get(workspaces::members))
        .route(
            "/workspaces/{id}/members/{user_id}",
            axum::routing::put(workspaces::set_role).delete(workspaces::remove_member),
        )
        .route(
            "/workspaces/{id}/invitations",
            get(workspaces::invitations).post(workspaces::invite),
        )
        .route(
            "/workspaces/{id}/invitations/{invitation_id}",
            axum::routing::delete(workspaces::revoke_invitation),
        )
        .route("/invitations/{token}", get(workspaces::preview_invitation))
        .route(
            "/invitations/{token}/accept",
            post(workspaces::accept_invitation),
        )
        .route(
            "/snippets",
            get(workspaces::list_snippets).post(workspaces::create_snippet),
        )
        .route(
            "/snippets/{id}",
            get(workspaces::get_snippet)
                .put(workspaces::update_snippet)
                .delete(workspaces::delete_snippet),
        )
        .route(
            "/connection-groups",
            get(connections::list_groups).post(connections::create_group),
        )
        .route(
            "/connection-groups/{id}",
            axum::routing::put(connections::update_group).delete(connections::delete_group),
        )
        // Schema explorer
        .route("/connections/{id}/schemas", get(schema::schemas))
        .route("/connections/{id}/tables", get(schema::tables))
        .route("/connections/{id}/catalog", get(schema::catalog))
        .route(
            "/connections/{id}/tables/{table}/columns",
            get(schema::columns),
        )
        .route(
            "/connections/{id}/tables/{table}/indexes",
            get(schema::indexes),
        )
        .route(
            "/connections/{id}/tables/{table}/relationships",
            get(schema::relationships),
        )
        .route(
            "/connections/{id}/tables/{table}/constraints",
            get(schema::constraints),
        )
        .route("/connections/{id}/tables/{table}/ddl", get(schema::ddl))
        .route("/connections/{id}/functions", get(schema::functions))
        .route("/connections/{id}/functions/{oid}", get(schema::function))
        .route("/connections/{id}/triggers", get(schema::triggers))
        .route("/connections/{id}/objects", get(schema::objects))
        .route("/connections/{id}/search", get(schema::search))
        // ER diagrams
        .route("/connections/{id}/schema-graph", get(diagrams::graph))
        .route(
            "/connections/{id}/diagram-layouts/{schema}",
            get(diagrams::get_layout)
                .put(diagrams::put_layout)
                .delete(diagrams::delete_layout),
        )
        // Monitoring
        .route(
            "/connections/{id}/monitor/activity",
            get(monitoring::activity),
        )
        .route("/connections/{id}/monitor/locks", get(monitoring::locks))
        .route("/connections/{id}/monitor/sizes", get(monitoring::sizes))
        .route(
            "/connections/{id}/monitor/top-queries",
            get(monitoring::top_queries),
        )
        .route(
            "/connections/{id}/monitor/backends/{pid}/cancel",
            post(monitoring::cancel),
        )
        .route(
            "/connections/{id}/monitor/backends/{pid}/terminate",
            post(monitoring::terminate),
        )
        // Data Studio
        .route("/connections/{id}/data/browse", post(data::browse))
        .route("/connections/{id}/data/preview", post(data::preview))
        .route("/connections/{id}/data/apply", post(data::apply))
        .route("/connections/{id}/data/export", post(data::export))
        // Import, export and mock data
        .route("/connections/{id}/exports", post(data_jobs::export))
        .route("/connections/{id}/imports", post(data_jobs::create_import))
        .route(
            "/imports/{id}/data",
            axum::routing::put(data_jobs::upload).layer(DefaultBodyLimit::max(
                crate::models::data_jobs::MAX_UPLOAD_CHUNK_BYTES + 1024,
            )),
        )
        .route("/imports/{id}/analyze", post(data_jobs::analyze))
        .route("/imports/{id}/check", post(data_jobs::check))
        .route("/imports/{id}/run", post(data_jobs::run_import))
        .route(
            "/imports/{id}",
            get(data_jobs::import_status).delete(data_jobs::delete_import),
        )
        .route(
            "/connections/{id}/mock-data/preview",
            post(data_jobs::mock_preview),
        )
        .route("/connections/{id}/mock-data/run", post(data_jobs::mock_run))
        .route("/data-jobs", get(data_jobs::list_jobs))
        .route("/data-jobs/{id}", get(data_jobs::get_job))
        .route("/data-jobs/{id}/cancel", post(data_jobs::cancel_job))
        // SQL execution
        .route("/query/execute", post(query::execute))
        .route("/query/explain", post(query::explain))
        .route("/query/{execution_id}/cancel", post(query::cancel))
        // History
        .route(
            "/history",
            get(library::list_history).delete(library::clear_history),
        )
        .route(
            "/history/{id}",
            get(library::get_history).delete(library::delete_history),
        )
        .route(
            "/history/{id}/pin",
            axum::routing::put(library::pin_history),
        )
        // Saved queries and collections
        .route(
            "/queries",
            get(library::list_saved).post(library::create_saved),
        )
        .route(
            "/queries/{id}",
            get(library::get_saved)
                .put(library::update_saved)
                .delete(library::delete_saved),
        )
        .route("/queries/{id}/pin", axum::routing::put(library::pin_saved))
        .route("/tags", get(library::tags))
        .route(
            "/collections",
            get(library::list_collections).post(library::create_collection),
        )
        .route(
            "/collections/{id}",
            axum::routing::put(library::update_collection).delete(library::delete_collection),
        )
        .route("/stats", get(library::stats))
        // Schema diff and migrations
        .route("/schema-diff", post(migrations::schema_diff))
        .route(
            "/migration-projects",
            get(migrations::list_projects).post(migrations::create_project),
        )
        .route(
            "/migration-projects/{id}",
            axum::routing::delete(migrations::delete_project),
        )
        .route(
            "/migration-projects/{id}/migrations",
            get(migrations::list_migrations).post(migrations::create_migration),
        )
        .route("/migration-projects/{id}/status", get(migrations::status))
        .route(
            "/migrations/{id}",
            get(migrations::get_migration)
                .put(migrations::update_migration)
                .delete(migrations::delete_migration),
        )
        .route("/migrations/{id}/apply", post(migrations::apply))
        .route("/migrations/{id}/rollback", post(migrations::rollback))
        .route("/migration-runs", get(migrations::runs))
        // Performance
        .route("/performance/fingerprints", get(performance::fingerprints))
        .route(
            "/performance/fingerprints/{fingerprint}",
            get(performance::timeline),
        )
        .route(
            "/plans",
            get(performance::list_plans).post(performance::create_plan),
        )
        .route(
            "/plans/{id}",
            get(performance::get_plan).delete(performance::delete_plan),
        )
        // Charts and dashboards
        .route(
            "/dashboards",
            get(dashboards::list).post(dashboards::create),
        )
        .route(
            "/dashboards/{id}",
            get(dashboards::get)
                .put(dashboards::update)
                .delete(dashboards::delete),
        )
        .route("/dashboards/{id}/widgets", post(dashboards::add_widget))
        .route(
            "/dashboards/{id}/layout",
            axum::routing::put(dashboards::reorder),
        )
        .route(
            "/dashboards/{id}/widgets/{widget_id}",
            axum::routing::put(dashboards::update_widget).delete(dashboards::delete_widget),
        )
        .route(
            "/dashboards/{id}/widgets/{widget_id}/run",
            post(dashboards::run_widget),
        )
        // Share links (the public read needs no account)
        .route("/shares", get(shares::list).post(shares::create))
        .route("/shares/{id}/revoke", post(shares::revoke))
        .route("/shares/{id}/refresh", post(shares::refresh))
        .route("/public/shares/{token}", get(shares::open))
        // Scheduled queries
        .route("/schedules", get(schedules::list).post(schedules::create))
        .route(
            "/schedules/{id}",
            get(schedules::get)
                .put(schedules::update)
                .delete(schedules::delete),
        )
        .route("/schedules/{id}/runs", get(schedules::runs))
        .route("/schedules/{id}/run", post(schedules::run_now))
        // AI SQL assistant
        .route("/assistant/explain", post(handlers::assistant::explain))
        .route("/assistant/fix", post(handlers::assistant::fix))
        .route("/assistant/usage", get(handlers::assistant::usage))
        .route(
            "/workspaces/{id}/assistant",
            get(handlers::assistant::workspace_settings)
                .put(handlers::assistant::update_workspace_settings),
        )
        // Workspace
        .route(
            "/workspace/tabs",
            get(workspace::get_tabs).put(workspace::put_tabs),
        )
        .route(
            "/workspace/settings",
            get(workspace::get_settings).put(workspace::put_settings),
        );

    // HSTS only makes sense when the API is served over HTTPS, which is
    // exactly when Secure cookies are enabled.
    let hsts = state.config.cookie_secure;

    // Layers listed later wrap the ones before them (outermost last).
    Router::new()
        .route("/health", get(handlers::health::health))
        .route("/metrics", get(metrics::handler))
        .nest("/api", api)
        .fallback(handlers::not_found)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        // Client address and request id for audit events.
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            crate::services::audit::capture,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            metrics::track,
        ))
        // Runs inside CORS so preflight requests are answered first.
        .layer(axum::middleware::from_fn(csrf::require_csrf_header))
        .layer(TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            state.config.request_timeout,
        ))
        .layer(cors_layer(&state.config.cors_origins))
        .layer(CatchPanicLayer::custom(observability::panic_response))
        .layer(axum::middleware::map_response(
            move |mut res: axum::response::Response| async move {
                observability::apply_security_headers(res.headers_mut(), hsts);
                res
            },
        ))
        .layer(PropagateRequestIdLayer::new(REQUEST_ID))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(observability::RequestSpan)
                .on_request(())
                .on_response(observability::LogResponse)
                // 5xx responses are already logged by `LogResponse`.
                .on_failure(()),
        )
        .layer(SetRequestIdLayer::new(REQUEST_ID, MakeRequestUuid))
        .with_state(state)
}

fn cors_layer(origins: &[String]) -> CorsLayer {
    let allowed: Vec<HeaderValue> = origins
        .iter()
        .filter_map(|o| HeaderValue::from_str(o).ok())
        .collect();
    CorsLayer::new()
        .allow_origin(AllowOrigin::list(allowed))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            HeaderName::from_static(csrf::CSRF_HEADER),
        ])
        .allow_credentials(true)
}
