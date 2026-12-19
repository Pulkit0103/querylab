//! Phase 13b: scheduled queries — delivery to webhooks and Slack, alert
//! conditions, failures, claiming due runs once, permissions and the
//! destination checks.

mod common;

use std::sync::{Arc, Mutex};

use axum::{http::StatusCode, routing::post, Json, Router};
use common::{api, register, sample_connection, send};
use querylab_api::database::schedules as repo;
use serde_json::{json, Value};
use sqlx::PgPool;

async fn call(
    app: &Router,
    token: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let (status, json) = send(app, api(method, path, body, Some(token))).await;
    (status.as_u16(), json)
}

async fn create(app: &Router, token: &str, path: &str, body: Value) -> Value {
    let (status, created) = call(app, token, "POST", path, Some(body)).await;
    assert_eq!(status, 201, "POST {path}: {created}");
    created
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_string()
}

/// A local receiver: `/hook` records bodies, `/fail` answers 500.
async fn receiver() -> (String, Arc<Mutex<Vec<Value>>>) {
    let seen: Arc<Mutex<Vec<Value>>> = Arc::default();
    let store = seen.clone();
    let app = Router::new()
        .route(
            "/hook",
            post(move |Json(body): Json<Value>| {
                let store = store.clone();
                async move {
                    store.lock().unwrap().push(body);
                    StatusCode::OK
                }
            }),
        )
        .route(
            "/fail",
            post(|| async { StatusCode::INTERNAL_SERVER_ERROR }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), seen)
}

/// A user with a sample connection and a saved query on it.
async fn setup(app: &Router, email: &str) -> (String, String) {
    let token = register(app, email).await;
    let conn = id(&create(app, &token, "/api/connections", sample_connection("Sample")).await);
    let query = create(
        app,
        &token,
        "/api/queries",
        json!({
            "name": "Order statuses", "connection_id": conn,
            "sql_content": "select status, count(*) as n from sales.orders group by status order by status",
        }),
    )
    .await;
    (token, id(&query))
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn schedules_deliver_results(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool.clone());
    let (base, seen) = receiver().await;
    let (me, query) = setup(&app, "scheduler@example.com").await;

    let hook = create(
        &app,
        &me,
        "/api/schedules",
        json!({
            "saved_query_id": query, "name": "Daily statuses", "frequency": "daily", "hour": 7, "minute": 30,
            "destination": "webhook", "destination_url": format!("{base}/hook"),
        }),
    )
    .await;
    assert_eq!(hook["query_name"], "Order statuses");
    assert_eq!(hook["destination_host"], "127.0.0.1");
    assert!(hook.get("destination_url").is_none() && hook.get("destination_encrypted").is_none());
    assert_eq!(hook["enabled"], true);
    let next: chrono::DateTime<chrono::Utc> =
        hook["next_run_at"].as_str().unwrap().parse().unwrap();
    assert!(next > chrono::Utc::now());
    assert_eq!(next.format("%H:%M").to_string(), "07:30");

    // The URL is encrypted at rest.
    let stored: Vec<u8> = sqlx::query_scalar("SELECT destination_encrypted FROM query_schedules")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&stored).contains("/hook"));

    // Send now: delivered with the result.
    let (status, run) = call(
        &app,
        &me,
        "POST",
        &format!("/api/schedules/{}/run", id(&hook)),
        None,
    )
    .await;
    assert_eq!(status, 200, "{run}");
    assert_eq!(run["status"], "delivered", "{run}");
    assert_eq!(run["manual"], true);
    assert_eq!(run["row_count"], 4);
    {
        let bodies = seen.lock().unwrap();
        assert_eq!(bodies.len(), 1);
        assert_eq!(bodies[0]["event"], "schedule.result");
        assert_eq!(bodies[0]["schedule"], "Daily statuses");
        assert_eq!(bodies[0]["columns"], json!(["status", "n"]));
        assert_eq!(bodies[0]["rows"].as_array().unwrap().len(), 4);
    }

    // Slack: a text message.
    let slack = create(
        &app,
        &me,
        "/api/schedules",
        json!({
            "saved_query_id": query, "name": "Morning post", "frequency": "hourly",
            "destination": "slack", "destination_url": format!("{base}/hook"),
        }),
    )
    .await;
    call(
        &app,
        &me,
        "POST",
        &format!("/api/schedules/{}/run", id(&slack)),
        None,
    )
    .await;
    let text = seen.lock().unwrap()[1]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        text.contains("*Morning post*")
            && text.contains("Order statuses")
            && text.contains("status | n"),
        "{text}"
    );

    // Alerts: nothing is sent while the condition does not match.
    let (status, _) = call(
        &app,
        &me,
        "PUT",
        &format!("/api/schedules/{}", id(&hook)),
        Some(json!({ "condition": "value_above", "threshold": 1e12 })),
    )
    .await;
    assert_eq!(status, 200);
    let (_, run) = call(
        &app,
        &me,
        "POST",
        &format!("/api/schedules/{}/run", id(&hook)),
        None,
    )
    .await;
    assert_eq!(run["status"], "skipped");
    assert_eq!(seen.lock().unwrap().len(), 2);
    let (status, body) = call(
        &app,
        &me,
        "PUT",
        &format!("/api/schedules/{}", id(&hook)),
        Some(json!({ "condition": "value_below", "threshold": null })),
    )
    .await;
    assert_eq!(status, 422, "{body}");

    // Failures are recorded; ten in a row turn the schedule off.
    let (status, failing) = call(
        &app,
        &me,
        "PUT",
        &format!("/api/schedules/{}", id(&slack)),
        Some(json!({ "destination_url": format!("{base}/fail") })),
    )
    .await;
    assert_eq!(status, 200, "{failing}");
    let (_, run) = call(
        &app,
        &me,
        "POST",
        &format!("/api/schedules/{}/run", id(&slack)),
        None,
    )
    .await;
    assert_eq!(run["status"], "failed");
    assert!(
        run["error"].as_str().unwrap().contains("answered 500"),
        "{run}"
    );
    sqlx::query("UPDATE query_schedules SET consecutive_failures = 9 WHERE id = $1::uuid")
        .bind(id(&slack))
        .execute(&pool)
        .await
        .unwrap();
    call(
        &app,
        &me,
        "POST",
        &format!("/api/schedules/{}/run", id(&slack)),
        None,
    )
    .await;
    let (_, after) = call(
        &app,
        &me,
        "GET",
        &format!("/api/schedules/{}", id(&slack)),
        None,
    )
    .await;
    assert_eq!(after["enabled"], false);
    assert_eq!(after["last_status"], "failed");
    // Turning it back on resets the count.
    let (_, back) = call(
        &app,
        &me,
        "PUT",
        &format!("/api/schedules/{}", id(&slack)),
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(back["consecutive_failures"], 0);

    let (_, runs) = call(
        &app,
        &me,
        "GET",
        &format!("/api/schedules/{}/runs", id(&slack)),
        None,
    )
    .await;
    assert_eq!(runs.as_array().unwrap().len(), 3);
    assert_eq!(runs[0]["status"], "failed");

    // Deleting the saved query removes its schedules.
    call(&app, &me, "DELETE", &format!("/api/queries/{query}"), None).await;
    let (_, list) = call(&app, &me, "GET", "/api/schedules", None).await;
    assert_eq!(list.as_array().unwrap().len(), 0);
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn due_schedules_are_claimed_once(pool: PgPool) {
    let (app, state) = common::app_with_pool(pool.clone());
    let (base, seen) = receiver().await;
    let (me, query) = setup(&app, "due@example.com").await;
    let s = create(
        &app,
        &me,
        "/api/schedules",
        json!({
            "saved_query_id": query, "name": "Hourly", "frequency": "hourly", "minute": 5,
            "destination": "webhook", "destination_url": format!("{base}/hook"),
        }),
    )
    .await;
    assert!(repo::claim_due(&pool, 10).await.unwrap().is_empty());
    sqlx::query("UPDATE query_schedules SET next_run_at = now() - interval '1 minute'")
        .execute(&pool)
        .await
        .unwrap();
    // Two claims race: only one gets the schedule.
    let (a, b) = tokio::join!(repo::claim_due(&pool, 10), repo::claim_due(&pool, 10));
    let claimed: Vec<_> = a.unwrap().into_iter().chain(b.unwrap()).collect();
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].to_string(), id(&s));
    let (_, after) = call(
        &app,
        &me,
        "GET",
        &format!("/api/schedules/{}", id(&s)),
        None,
    )
    .await;
    let next: chrono::DateTime<chrono::Utc> =
        after["next_run_at"].as_str().unwrap().parse().unwrap();
    assert!(next > chrono::Utc::now());
    assert_eq!(next.format("%M").to_string(), "05");

    querylab_api::services::schedules::run_schedule(&state, claimed[0], false)
        .await
        .unwrap();
    assert_eq!(seen.lock().unwrap().len(), 1);
    let (_, runs) = call(
        &app,
        &me,
        "GET",
        &format!("/api/schedules/{}/runs", id(&s)),
        None,
    )
    .await;
    assert_eq!(runs[0]["manual"], false);
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn schedules_follow_roles_and_refuse_private_destinations(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool.clone());
    let owner = register(&app, "owner@example.com").await;
    let ws = id(&create(&app, &owner, "/api/workspaces", json!({ "name": "Team" })).await);
    let mut tokens = Vec::new();
    for (email, role) in [
        ("editor@example.com", "editor"),
        ("viewer@example.com", "viewer"),
    ] {
        let (_, inv) = call(
            &app,
            &owner,
            "POST",
            &format!("/api/workspaces/{ws}/invitations"),
            Some(json!({ "email": email, "role": role })),
        )
        .await;
        let invite = inv["link"]
            .as_str()
            .unwrap()
            .split("token=")
            .nth(1)
            .unwrap()
            .to_string();
        let t = register(&app, email).await;
        call(
            &app,
            &t,
            "POST",
            &format!("/api/invitations/{invite}/accept"),
            None,
        )
        .await;
        tokens.push(t);
    }
    let (editor, viewer) = (tokens[0].clone(), tokens[1].clone());
    let outsider = register(&app, "outsider@example.com").await;
    let mut conn = sample_connection("Team DB");
    conn["workspace_id"] = json!(ws);
    let conn = id(&create(&app, &owner, "/api/connections", conn).await);
    let query = id(&create(
        &app,
        &owner,
        "/api/queries",
        json!({ "workspace_id": ws, "name": "One", "connection_id": conn, "sql_content": "select 1" }),
    )
    .await);
    let body = json!({
        "saved_query_id": query, "name": "S", "frequency": "daily",
        "destination": "webhook", "destination_url": "https://hooks.example.com/x",
    });

    assert_eq!(
        call(&app, &viewer, "POST", "/api/schedules", Some(body.clone()))
            .await
            .0,
        403
    );
    assert_eq!(
        call(
            &app,
            &outsider,
            "POST",
            "/api/schedules",
            Some(body.clone())
        )
        .await
        .0,
        404
    );
    let s = create(&app, &owner, "/api/schedules", body.clone()).await;
    let path = format!("/api/schedules/{}", id(&s));
    // Members see schedules; only the creator or an admin changes them.
    assert_eq!(call(&app, &viewer, "GET", &path, None).await.0, 200);
    assert_eq!(
        call(&app, &editor, "PUT", &path, Some(json!({ "name": "Mine" })))
            .await
            .0,
        403
    );
    assert_eq!(
        call(&app, &editor, "POST", &format!("{path}/run"), None)
            .await
            .0,
        403
    );
    assert_eq!(call(&app, &outsider, "GET", &path, None).await.0, 404);
    assert_eq!(call(&app, &editor, "DELETE", &path, None).await.0, 403);

    // Without private networks, internal and plain-http destinations are refused.
    let (strict, _) = common::app_with_config(pool, |c| c.allow_private_networks = false);
    for url in [
        "https://127.0.0.1/hook",
        "https://169.254.169.254/latest/meta-data",
        "https://metadata.google.internal/x",
        "http://hooks.example.com/x",
        "https://user:secret@hooks.example.com/x",
    ] {
        let mut b = body.clone();
        b["destination_url"] = json!(url);
        let (status, err) = call(&strict, &owner, "POST", "/api/schedules", Some(b)).await;
        assert_eq!(status, 422, "{url}: {err}");
    }
}
