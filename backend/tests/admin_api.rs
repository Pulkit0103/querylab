//! Phase 16: the admin console — hidden from non-admins, usage numbers,
//! search, and suspending and reinstating accounts.

mod common;

use axum::{body::Body, http::Request, Router};
use common::{api, register, send, send_full, session_token};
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

async fn login(app: &Router, email: &str, password: &str) -> (u16, Value, Option<String>) {
    let (status, headers, body) = send_full(
        app,
        api(
            "POST",
            "/api/auth/login",
            Some(json!({ "email": email, "password": password })),
            None,
        ),
    )
    .await;
    (status.as_u16(), body, session_token(&headers))
}

async fn make_admin(pool: &PgPool, email: &str) {
    sqlx::query("UPDATE users SET is_platform_admin = true WHERE email = $1")
        .bind(email)
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL"]
async fn the_console_is_for_platform_admins_only(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool.clone());
    let admin = register(&app, "admin@example.com").await;
    let someone = register(&app, "someone@example.com").await;
    register(&app, "analyst@example.com").await;

    // To everyone else the console does not exist.
    for path in [
        "/api/admin/overview",
        "/api/admin/users",
        "/api/admin/workspaces",
    ] {
        let (status, body) = call(&app, &someone, "GET", path, None).await;
        assert_eq!(status, 404, "{path}");
        assert_eq!(body["error"]["message"], "route not found");
    }
    make_admin(&pool, "admin@example.com").await;
    let (_, me) = call(&app, &admin, "GET", "/api/auth/me", None).await;
    assert_eq!(me["platform_admin"], true);

    let (status, overview) = call(&app, &admin, "GET", "/api/admin/overview", None).await;
    assert_eq!(status, 200, "{overview}");
    assert_eq!(overview["users"], 3);
    assert_eq!(overview["users_new_7d"], 3);
    assert_eq!(overview["active_users_7d"], 3);
    assert_eq!(overview["workspaces"], 3);
    assert_eq!(overview["suspended_users"], 0);

    let (_, users) = call(&app, &admin, "GET", "/api/admin/users?q=ANALYST", None).await;
    assert_eq!(users["total"], 1);
    assert_eq!(users["items"][0]["email"], "analyst@example.com");
    assert_eq!(users["items"][0]["workspaces"], 1);
    let (_, all) = call(&app, &admin, "GET", "/api/admin/users", None).await;
    assert_eq!(all["total"], 3);
    // Wildcards are matched literally.
    let (_, none) = call(&app, &admin, "GET", "/api/admin/users?q=%25", None).await;
    assert_eq!(none["total"], 0);
    let (_, workspaces) = call(&app, &admin, "GET", "/api/admin/workspaces", None).await;
    assert_eq!(workspaces["total"], 3);
    assert!(workspaces["items"][0]["owner_email"].is_string());

    // Not through an API token, even an admin's.
    let (_, created) = call(
        &app,
        &admin,
        "POST",
        "/api/api-tokens",
        Some(json!({ "name": "t", "scope": "write" })),
    )
    .await;
    let secret = created["secret"].as_str().unwrap();
    let req = Request::builder()
        .uri("/api/admin/overview")
        .header("authorization", format!("Bearer {secret}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&app, req).await.0.as_u16(), 403);
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL"]
async fn suspended_accounts_are_locked_out_until_reinstated(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool.clone());
    let admin = register(&app, "admin@example.com").await;
    let user = register(&app, "user@example.com").await;
    make_admin(&pool, "admin@example.com").await;
    let (_, created) = call(
        &app,
        &user,
        "POST",
        "/api/api-tokens",
        Some(json!({ "name": "t", "scope": "read" })),
    )
    .await;
    let secret = created["secret"].as_str().unwrap().to_string();
    let user_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'user@example.com'")
            .fetch_one(&pool)
            .await
            .unwrap();

    let (status, _) = call(
        &app,
        &admin,
        "POST",
        &format!("/api/admin/users/{user_id}/suspend"),
        Some(json!({ "reason": "Abuse report" })),
    )
    .await;
    assert_eq!(status, 204);

    // Sessions end, tokens stop, and signing in is refused (only after the
    // right password, so suspension does not reveal accounts).
    assert_eq!(call(&app, &user, "GET", "/api/auth/me", None).await.0, 401);
    let req = Request::builder()
        .uri("/api/auth/me")
        .header("authorization", format!("Bearer {secret}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&app, req).await.0.as_u16(), 401);
    let (status, body, _) = login(&app, "user@example.com", "correct horse battery").await;
    assert_eq!(status, 403, "{body}");
    assert!(body["error"]["message"]
        .as_str()
        .unwrap()
        .contains("suspended"));
    let (status, _, _) = login(&app, "user@example.com", "wrong password here").await;
    assert_eq!(status, 401);

    let (_, users) = call(&app, &admin, "GET", "/api/admin/users?q=user@", None).await;
    assert!(users["items"][0]["suspended_at"].is_string());
    assert_eq!(users["items"][0]["suspended_reason"], "Abuse report");
    let (_, overview) = call(&app, &admin, "GET", "/api/admin/overview", None).await;
    assert_eq!(overview["suspended_users"], 1);

    // Reinstated: signing in works again.
    let (status, _) = call(
        &app,
        &admin,
        "POST",
        &format!("/api/admin/users/{user_id}/reinstate"),
        None,
    )
    .await;
    assert_eq!(status, 204);
    let (status, _, session) = login(&app, "user@example.com", "correct horse battery").await;
    assert_eq!(status, 200);
    assert_eq!(
        call(&app, &session.unwrap(), "GET", "/api/auth/me", None)
            .await
            .0,
        200
    );

    // No lock-outs: not yourself, not another admin.
    let admin_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'admin@example.com'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let (status, _) = call(
        &app,
        &admin,
        "POST",
        &format!("/api/admin/users/{admin_id}/suspend"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, 400);
    make_admin(&pool, "user@example.com").await;
    let (status, _) = call(
        &app,
        &admin,
        "POST",
        &format!("/api/admin/users/{user_id}/suspend"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, 400);
    let (status, _) = call(
        &app,
        &admin,
        "POST",
        &format!("/api/admin/users/{}/suspend", uuid::Uuid::new_v4()),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, 404);

    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action IN ('admin.user_suspended', 'admin.user_reinstated')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 2);
}
