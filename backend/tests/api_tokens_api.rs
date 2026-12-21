//! Phase 15: personal API tokens and the OpenAPI document.

mod common;

use axum::{body::Body, http::Request, Router};
use common::{api, register, sample_connection, send};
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

/// A request the way a script sends it: bearer token, no CSRF header.
fn script(method: &str, path: &str, body: Option<Value>, token: &str) -> Request<Body> {
    let builder = Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", format!("Bearer {token}"));
    match body {
        Some(b) => builder
            .header("content-type", "application/json")
            .body(Body::from(b.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    }
}

async fn as_script(
    app: &Router,
    token: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let (status, json) = send(app, script(method, path, body, token)).await;
    (status.as_u16(), json)
}

async fn token(app: &Router, session: &str, scope: &str) -> (String, Value) {
    let (status, created) = call(
        app,
        session,
        "POST",
        "/api/api-tokens",
        Some(json!({ "name": format!("{scope} token"), "scope": scope })),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    (created["secret"].as_str().unwrap().to_string(), created)
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn tokens_act_within_their_scope(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool.clone());
    let session = register(&app, "dev@example.com").await;
    let (_, conn) = call(
        &app,
        &session,
        "POST",
        "/api/connections",
        Some(sample_connection("Sample")),
    )
    .await;
    let conn = conn["id"].as_str().unwrap().to_string();

    let (read, created) = token(&app, &session, "read").await;
    assert!(read.starts_with("ql_pat_"));
    assert!(created["prefix"].as_str().unwrap().starts_with("ql_pat_"));
    assert!(read.starts_with(created["prefix"].as_str().unwrap()));
    let (query, _) = token(&app, &session, "query").await;
    let (write, _) = token(&app, &session, "write").await;

    // Only hashes are stored; the list never shows a secret.
    let stored: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM api_tokens WHERE token_hash = convert_to($1, 'UTF8')",
    )
    .bind(&read)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, 0);
    let (_, list) = call(&app, &session, "GET", "/api/api-tokens", None).await;
    assert_eq!(list.as_array().unwrap().len(), 3);
    assert!(list
        .as_array()
        .unwrap()
        .iter()
        .all(|t| t.get("secret").is_none()));

    let execute = json!({ "connection_id": conn, "query": "select 6 * 7 as answer" });
    let save = json!({ "name": "From a script", "sql_content": "select 1" });

    // read: GETs only.
    let (status, me) = as_script(&app, &read, "GET", "/api/auth/me", None).await;
    assert_eq!(status, 200);
    assert_eq!(me["email"], "dev@example.com");
    assert_eq!(
        as_script(&app, &read, "GET", "/api/connections", None)
            .await
            .0,
        200
    );
    let (status, body) = as_script(
        &app,
        &read,
        "POST",
        "/api/query/execute",
        Some(execute.clone()),
    )
    .await;
    assert_eq!(status, 403, "{body}");
    assert!(body["error"]["message"]
        .as_str()
        .unwrap()
        .contains("read scope"));

    // query: also runs queries, without a CSRF header.
    let (status, body) = as_script(
        &app,
        &query,
        "POST",
        "/api/query/execute",
        Some(execute.clone()),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["rows"][0][0], 42);
    assert_eq!(
        as_script(&app, &query, "POST", "/api/queries", Some(save.clone()))
            .await
            .0,
        403
    );

    // write: everything else too.
    let (status, body) = as_script(&app, &write, "POST", "/api/queries", Some(save)).await;
    assert_eq!(status, 201, "{body}");

    // No token manages tokens, account security or access.
    for (method, path, body) in [
        ("GET", "/api/api-tokens", None),
        (
            "POST",
            "/api/api-tokens",
            Some(json!({ "name": "escalate", "scope": "write" })),
        ),
        (
            "POST",
            "/api/auth/password",
            Some(
                json!({ "current_password": "correct horse battery", "new_password": "something else entirely" }),
            ),
        ),
        ("GET", "/api/auth/sessions", None),
        ("POST", "/api/auth/logout", None),
    ] {
        let (status, err) = as_script(&app, &write, method, path, body).await;
        assert_eq!(status, 403, "{method} {path}: {err}");
    }

    // A browser request with a cookie still needs the CSRF header.
    let with_cookie = Request::builder()
        .method("POST")
        .uri("/api/query/execute")
        .header("authorization", format!("Bearer {query}"))
        .header("cookie", format!("ql_session={session}"))
        .header("content-type", "application/json")
        .body(Body::from(execute.to_string()))
        .unwrap();
    let (status, body) = send(&app, with_cookie).await;
    assert_eq!(status.as_u16(), 403, "{body}");
    assert_eq!(body["error"]["message"], "missing CSRF header");

    // Revoked, expired and unknown tokens are refused.
    let id = list
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["scope"] == "read")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let other = register(&app, "other@example.com").await;
    assert_eq!(
        call(
            &app,
            &other,
            "DELETE",
            &format!("/api/api-tokens/{id}"),
            None
        )
        .await
        .0,
        404
    );
    assert_eq!(
        call(
            &app,
            &session,
            "DELETE",
            &format!("/api/api-tokens/{id}"),
            None
        )
        .await
        .0,
        204
    );
    assert_eq!(
        as_script(&app, &read, "GET", "/api/auth/me", None).await.0,
        401
    );
    sqlx::query(
        "UPDATE api_tokens SET expires_at = now() - interval '1 second' WHERE scope = 'query'",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        as_script(&app, &query, "GET", "/api/auth/me", None).await.0,
        401
    );
    assert_eq!(
        as_script(&app, "ql_pat_not-a-real-token", "GET", "/api/auth/me", None)
            .await
            .0,
        401
    );
    let (_, list) = call(&app, &session, "GET", "/api/api-tokens", None).await;
    let write_row = list
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["scope"] == "write")
        .unwrap();
    assert!(write_row["last_used_at"].is_string());
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL"]
async fn the_demo_account_cannot_create_tokens(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool.clone());
    let session = register(&app, "demo@example.com").await;
    sqlx::query("UPDATE users SET is_demo = true")
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = call(
        &app,
        &session,
        "POST",
        "/api/api-tokens",
        Some(json!({ "name": "x", "scope": "read" })),
    )
    .await;
    assert_eq!(status, 403);
    assert_eq!(body["error"]["code"], "demo_account");
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL"]
async fn every_documented_operation_exists(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool);
    let (status, doc) = send(
        &app,
        Request::builder()
            .uri("/api/openapi.json")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status.as_u16(), 200);
    assert_eq!(doc["openapi"], "3.1.0");
    let session = register(&app, "docs@example.com").await;
    let (write, _) = token(&app, &session, "write").await;
    let paths = doc["paths"].as_object().unwrap();
    assert!(paths.len() >= 15);
    for (path, ops) in paths {
        let concrete = path
            .replace("{table}", "public.missing")
            .replace("{id}", "00000000-0000-0000-0000-000000000000")
            .replace("{widget_id}", "00000000-0000-0000-0000-000000000000")
            .replace("{execution_id}", "00000000-0000-0000-0000-000000000000");
        for method in ops.as_object().unwrap().keys() {
            let body = (method != "get").then(|| json!({}));
            let (status, body) =
                as_script(&app, &write, &method.to_uppercase(), &concrete, body).await;
            assert_ne!(status, 405, "{method} {path} is not routed");
            assert_ne!(
                body["error"]["message"], "route not found",
                "{method} {path} is not routed"
            );
        }
    }
}
