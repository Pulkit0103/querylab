//! Phase 11: the shared demo account — one-click sign-in, the allow-list,
//! read-only execution, no client details stored, and the daily reset.

mod common;

use axum::Router;
use common::{api, register, sample_connection, send, send_full, session_token};
use querylab_api::services::demo;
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

/// Registers an account with a sample connection, then makes it the demo.
async fn demo_account(app: &Router, pool: &PgPool, email: &str) -> String {
    let token = register(app, email).await;
    let (status, conn) = call(
        app,
        &token,
        "POST",
        "/api/connections",
        Some(sample_connection("Demo DB")),
    )
    .await;
    assert_eq!(status, 201, "{conn}");
    sqlx::query("UPDATE users SET is_demo = true WHERE email = $1")
        .bind(email)
        .execute(pool)
        .await
        .unwrap();
    conn["id"].as_str().unwrap().to_string()
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL"]
async fn demo_sign_in_is_offered_only_when_set_up(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool.clone());
    let (_, options) = send(&app, api("GET", "/api/auth/options", None, None)).await;
    assert_eq!(options["demo"], false);
    let (status, body) = send(&app, api("POST", "/api/auth/demo", None, None)).await;
    assert_eq!(status, 404, "{body}");

    register(&app, "demo@example.com").await;
    sqlx::query("UPDATE users SET is_demo = true WHERE email = 'demo@example.com'")
        .execute(&pool)
        .await
        .unwrap();
    let (_, options) = send(&app, api("GET", "/api/auth/options", None, None)).await;
    assert_eq!(options["demo"], true);

    let (status, headers, user) = send_full(&app, api("POST", "/api/auth/demo", None, None)).await;
    assert_eq!(status, 200, "{user}");
    assert_eq!(user["email"], "demo@example.com");
    assert_eq!(user["demo"], true);
    let token = session_token(&headers).expect("session cookie");
    let (status, me) = call(&app, &token, "GET", "/api/auth/me", None).await;
    assert_eq!(status, 200);
    assert_eq!(me["demo"], true);

    // Demo sessions keep no client details and are short-lived.
    let (ip, ua, hours): (Option<String>, Option<String>, f64) = sqlx::query_as(
        "SELECT ip::text, user_agent, (extract(epoch from expires_at - now()) / 3600)::float8 \
         FROM sessions s JOIN users u ON u.id = s.user_id \
         WHERE u.is_demo ORDER BY s.created_at DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(ip.is_none() && ua.is_none());
    assert!(hours <= 12.01, "{hours}");
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn demo_account_is_limited_to_the_allow_list(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool.clone());
    let connection_id = demo_account(&app, &pool, "demo@example.com").await;
    // The known password still works, like the one-click sign-in.
    let (status, headers, _) = send_full(
        &app,
        api(
            "POST",
            "/api/auth/login",
            Some(json!({ "email": "demo@example.com", "password": "correct horse battery" })),
            None,
        ),
    )
    .await;
    assert_eq!(status, 200);
    let token = session_token(&headers).unwrap();

    // Reading and querying work.
    let (status, list) = call(&app, &token, "GET", "/api/connections", None).await;
    assert_eq!(status, 200);
    assert_eq!(list.as_array().unwrap().len(), 1);
    let (status, body) = call(
        &app,
        &token,
        "POST",
        "/api/query/execute",
        Some(json!({ "connection_id": connection_id, "query": "select count(*) as n from sales.orders" })),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    // Always read-only, whatever the connection allows.
    let (status, body) = call(
        &app,
        &token,
        "POST",
        "/api/query/execute",
        Some(json!({ "connection_id": connection_id, "query": "create temp table t (i int)" })),
    )
    .await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"]["details"]["sqlstate"], "25006");
    // Saving an example works.
    let (status, body) = call(
        &app,
        &token,
        "POST",
        "/api/queries",
        Some(json!({ "name": "Mine", "sql_content": "select 1", "connection_id": connection_id })),
    )
    .await;
    assert_eq!(status, 201, "{body}");

    // Account, connection and workspace management are refused.
    for (method, path, body) in [
        (
            "POST",
            "/api/auth/password".to_string(),
            Some(
                json!({ "current_password": "correct horse battery", "new_password": "something else entirely" }),
            ),
        ),
        ("POST", "/api/auth/2fa/enroll".to_string(), None),
        ("DELETE", "/api/auth/sessions".to_string(), None),
        ("GET", "/api/auth/sessions".to_string(), None),
        ("GET", "/api/audit-events".to_string(), None),
        (
            "POST",
            "/api/connections".to_string(),
            Some(sample_connection("Another")),
        ),
        ("DELETE", format!("/api/connections/{connection_id}"), None),
        (
            "POST",
            "/api/workspaces".to_string(),
            Some(json!({ "name": "Team" })),
        ),
        ("DELETE", "/api/history".to_string(), None),
        (
            "POST",
            format!("/api/connections/{connection_id}/mock-data/run"),
            Some(json!({})),
        ),
    ] {
        let (status, body) = call(&app, &token, method, &path, body).await;
        assert_eq!(status, 403, "{method} {path}: {body}");
        assert_eq!(body["error"]["code"], "demo_account", "{method} {path}");
    }

    // A password reset is accepted but never issued for the demo account.
    let (status, _) = send(
        &app,
        api(
            "POST",
            "/api/auth/password-reset",
            Some(json!({ "email": "demo@example.com" })),
            None,
        ),
    )
    .await;
    assert_eq!(status.as_u16(), 202);
    let resets: i64 = sqlx::query_scalar("SELECT count(*) FROM password_resets")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(resets, 0);

    // Other accounts are unaffected.
    let other = register(&app, "someone@example.com").await;
    let (status, _) = call(
        &app,
        &other,
        "POST",
        "/api/connections",
        Some(sample_connection("Mine")),
    )
    .await;
    assert_eq!(status, 201);
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn maintenance_resets_visitor_data_and_restores_examples(pool: PgPool) {
    let (app, state) = common::app_with_pool(pool.clone());
    let connection_id = demo_account(&app, &pool, "demo@example.com").await;
    let token = register(&app, "regular@example.com").await;

    demo::maintain(&state).await.unwrap();
    let examples: Vec<(String, Option<uuid::Uuid>)> = sqlx::query_as(
        "SELECT q.name, q.connection_id FROM saved_queries q JOIN users u ON u.id = q.user_id \
         WHERE u.is_demo ORDER BY q.name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(examples.len(), 6);
    assert!(examples
        .iter()
        .all(|(_, c)| c.map(|c| c.to_string()) == Some(connection_id.clone())));

    // Every example runs against the sample database.
    let demo_token = {
        let (_, headers, _) = send_full(&app, api("POST", "/api/auth/demo", None, None)).await;
        session_token(&headers).unwrap()
    };
    let (_, saved) = call(&app, &demo_token, "GET", "/api/queries", None).await;
    for q in saved.as_array().unwrap() {
        let (status, body) = call(
            &app,
            &demo_token,
            "POST",
            "/api/query/execute",
            Some(json!({ "connection_id": connection_id, "query": q["sql_content"] })),
        )
        .await;
        assert_eq!(status, 200, "{}: {body}", q["name"]);
    }

    // Running again changes nothing while the examples are fresh.
    demo::maintain(&state).await.unwrap();
    let count = |pool: PgPool| async move {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM saved_queries q JOIN users u ON u.id = q.user_id WHERE u.is_demo",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    assert_eq!(count(pool.clone()).await, 6);

    // A day later visitors' history and saved items are gone and the
    // examples are back; other users keep everything.
    call(
        &app,
        &token,
        "POST",
        "/api/queries",
        Some(json!({ "name": "Keep me", "sql_content": "select 1" })),
    )
    .await;
    for table in ["saved_queries", "query_history"] {
        let column = if table == "query_history" {
            "executed_at"
        } else {
            "created_at"
        };
        sqlx::query(&format!(
            "UPDATE {table} SET {column} = now() - interval '2 days'"
        ))
        .execute(&pool)
        .await
        .unwrap();
    }
    let history_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM query_history h JOIN users u ON u.id = h.user_id WHERE u.is_demo",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(history_before > 0);
    demo::maintain(&state).await.unwrap();
    let history_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM query_history h JOIN users u ON u.id = h.user_id WHERE u.is_demo",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(history_after, 0);
    assert_eq!(count(pool.clone()).await, 6);
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM saved_queries WHERE name = 'Keep me'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 1);
}
