use querylab_api::{build_router, config::Config, database, telemetry, AppState};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() {
    if let Err(err) = run().await {
        eprintln!("fatal: {err}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    // A missing .env file is fine; real deployments inject variables directly.
    let _ = dotenvy::dotenv();

    let config = Config::from_env()?;
    telemetry::init(
        &config.log_format,
        config.error_webhook_url.as_deref(),
        config.environment.is_production(),
    );

    let pool = database::create_pool(&config)?;
    if config.run_migrations {
        database::migrate(&pool, 10).await?;
        tracing::info!("metadata database migrations applied");
    } else if database::ping(&pool).await {
        tracing::info!("connected to metadata database");
    } else {
        tracing::warn!("metadata database is not reachable yet; continuing in degraded mode");
    }

    querylab_api::services::auth::spawn_session_cleanup(pool.clone());
    querylab_api::services::library::spawn_history_retention(pool.clone());
    querylab_api::services::audit::spawn_retention(pool.clone(), config.audit_retention_days);
    if config.run_migrations {
        match database::data_jobs::fail_interrupted(&pool).await {
            Ok(0) => {}
            Ok(n) => tracing::warn!(jobs = n, "marked interrupted data jobs as failed"),
            Err(err) => tracing::warn!(error = %err, "could not update interrupted data jobs"),
        }
    }

    if config.assistant.enabled {
        // Fails start-up on a provider that cannot be set up.
        querylab_api::services::assistant::provider::Provider::from_config(&config.assistant)?;
        tracing::info!(settings = %config.assistant.describe(), "AI assistant enabled");
        if config.environment.is_production()
            && config.assistant.tier == querylab_api::config::assistant::AssistantTier::Free
        {
            if config.assistant.allow_free_tier_for_customers {
                tracing::warn!("AI assistant: customer workspaces may use a free tier whose prompts the provider may use to improve its products");
            } else {
                tracing::info!(
                    "AI assistant: free tier, so only the demo account can use it in production"
                );
            }
        }
    } else {
        tracing::info!("AI assistant disabled");
    }

    let addr = config.bind_addr;
    let redis = config.redis_url.clone();
    let prefix = config.redis_prefix.clone();
    let state = AppState::new(config, pool);
    if let Some(url) = redis {
        // A Redis outage must not stop the API: it falls back to
        // per-instance limits (fine for a single instance).
        match querylab_api::services::shared_state::SharedStore::connect(&url, &prefix).await {
            Ok(store) => {
                state.attach_shared(store);
                tracing::info!("rate limits and executions are shared through Redis");
            }
            Err(err) => {
                tracing::error!(error = %err, "could not connect to Redis; using per-instance state")
            }
        }
    }
    // Resets shared demo accounts hourly (a no-op when there are none).
    querylab_api::services::demo::spawn_maintenance(state.clone());
    // Runs scheduled queries (instances share the work through the database).
    querylab_api::services::schedules::spawn_scheduler(state.clone());
    let app = build_router(state);

    let listener = TcpListener::bind(addr).await?;
    tracing::info!(%addr, "QueryLab API listening");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutdown signal received");
}
