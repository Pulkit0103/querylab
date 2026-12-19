//! Phase 13a: read-only share links — snapshots, the public read, refresh,
//! revoke, expiry and who may share.

mod common;

use axum::Router;
use common::{api, register, sample_connection, send};
use serde_json::{json, Value};
use sqlx::PgPool;

async fn call(
    app: &Router,
    token: Option<&str>,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let (status, json) = send(app, api(method, path, body, token)).await;
    (status.as_u16(), json)
}

async fn create(app: &Router, token: &str, path: &str, body: Value) -> Value {
    let (status, created) = call(app, Some(token), "POST", path, Some(body)).await;
    assert_eq!(status, 201, "POST {path}: {created}");
    created
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_string()
}

async fn public(app: &Router, token: &str) -> (u16, Value) {
    call(
        app,
        None,
        "GET",
        &format!("/api/public/shares/{token}"),
        None,
    )
    .await
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn query_links_publish_a_snapshot(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool.clone());
    let me = register(&app, "sharer@example.com").await;
    let conn = id(&create(&app, &me, "/api/connections", sample_connection("Sample")).await);
    let query = create(
        &app,
        &me,
        "/api/queries",
        json!({
            "name": "Departments", "description": "All of them", "connection_id": conn,
            "sql_content": "select name from public.departments order by name",
        }),
    )
    .await;

    let share = create(
        &app,
        &me,
        "/api/shares",
        json!({ "kind": "query", "target_id": id(&query), "expires_in_days": 7 }),
    )
    .await;
    assert_eq!(share["title"], "Departments");
    assert!(share["url"].as_str().unwrap().contains("/share/"));
    assert!(share["expires_at"].is_string());
    let token = share["token"].as_str().unwrap().to_string();
    // The token is never stored or listed.
    let stored: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM share_links WHERE token_hash = convert_to($1, 'UTF8')",
    )
    .bind(&token)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, 0);

    // Anyone with the link sees the snapshot, without the SQL.
    let (status, body) = public(&app, &token).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["title"], "Departments");
    let snapshot = &body["snapshot"];
    assert_eq!(snapshot["kind"], "query");
    assert_eq!(snapshot["description"], "All of them");
    assert!(snapshot.get("sql").is_none());
    assert_eq!(snapshot["result"]["row_count"], 5);
    assert_eq!(snapshot["result"]["columns"][0]["name"], "name");
    assert_eq!(snapshot["result"]["rows"][0][0], "Engineering");

    let (_, list) = call(&app, Some(&me), "GET", "/api/shares", None).await;
    assert_eq!(list[0]["view_count"], 1);
    assert!(list[0].get("token").is_none());

    // With SQL, when asked.
    let with_sql = create(
        &app,
        &me,
        "/api/shares",
        json!({ "kind": "query", "target_id": id(&query), "include_sql": true, "title": "Teams" }),
    )
    .await;
    let (_, body) = public(&app, with_sql["token"].as_str().unwrap()).await;
    assert_eq!(body["title"], "Teams");
    assert!(body["snapshot"]["sql"]
        .as_str()
        .unwrap()
        .contains("public.departments"));
    assert_eq!(body["expires_at"], Value::Null);

    // Refresh captures again; revoke and expiry end the link.
    let before = share["snapshot_at"].as_str().unwrap().to_string();
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    let (status, refreshed) = call(
        &app,
        Some(&me),
        "POST",
        &format!("/api/shares/{}/refresh", id(&share)),
        None,
    )
    .await;
    assert_eq!(status, 200, "{refreshed}");
    assert_ne!(refreshed["snapshot_at"].as_str().unwrap(), before);
    let (status, revoked) = call(
        &app,
        Some(&me),
        "POST",
        &format!("/api/shares/{}/revoke", id(&share)),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert!(revoked["revoked_at"].is_string());
    assert_eq!(public(&app, &token).await.0, 404);
    let (status, _) = call(
        &app,
        Some(&me),
        "POST",
        &format!("/api/shares/{}/refresh", id(&share)),
        None,
    )
    .await;
    assert_eq!(status, 409);

    sqlx::query("UPDATE share_links SET expires_at = now() - interval '1 minute'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        public(&app, with_sql["token"].as_str().unwrap()).await.0,
        404
    );
    assert_eq!(public(&app, "not-a-token").await.0, 404);

    // Deleting the query removes its links.
    let third = create(
        &app,
        &me,
        "/api/shares",
        json!({ "kind": "query", "target_id": id(&query) }),
    )
    .await;
    call(
        &app,
        Some(&me),
        "DELETE",
        &format!("/api/queries/{}", id(&query)),
        None,
    )
    .await;
    assert_eq!(public(&app, third["token"].as_str().unwrap()).await.0, 404);
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn dashboard_links_capture_every_widget(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool);
    let me = register(&app, "sharer@example.com").await;
    let conn = id(&create(&app, &me, "/api/connections", sample_connection("Sample")).await);
    let good = create(
        &app,
        &me,
        "/api/queries",
        json!({ "name": "Status", "connection_id": conn, "sql_content": "select status, count(*) as n from sales.orders group by 1" }),
    )
    .await;
    let broken = create(
        &app,
        &me,
        "/api/queries",
        json!({ "name": "Broken", "connection_id": conn, "sql_content": "select * from no_such_table" }),
    )
    .await;
    let d = id(&create(
        &app,
        &me,
        "/api/dashboards",
        json!({ "name": "Board", "description": "Numbers" }),
    )
    .await);
    for (q, title, chart) in [
        (
            &good,
            "Orders",
            json!({ "kind": "pie", "x": "status", "y": ["n"] }),
        ),
        (&broken, "Oops", json!({ "kind": "table" })),
    ] {
        create(
            &app,
            &me,
            &format!("/api/dashboards/{d}/widgets"),
            json!({ "saved_query_id": id(q), "title": title, "chart": chart }),
        )
        .await;
    }

    let share = create(
        &app,
        &me,
        "/api/shares",
        json!({ "kind": "dashboard", "target_id": d }),
    )
    .await;
    assert_eq!(share["kind"], "dashboard");
    let (status, body) = public(&app, share["token"].as_str().unwrap()).await;
    assert_eq!(status, 200, "{body}");
    let snapshot = &body["snapshot"];
    assert_eq!(snapshot["kind"], "dashboard");
    assert_eq!(snapshot["description"], "Numbers");
    let widgets = snapshot["widgets"].as_array().unwrap();
    assert_eq!(widgets.len(), 2);
    assert_eq!(widgets[0]["title"], "Orders");
    assert_eq!(widgets[0]["chart"]["kind"], "pie");
    assert_eq!(widgets[0]["result"]["row_count"], 4);
    assert!(widgets[0].get("sql").is_none());
    assert!(widgets[1].get("result").is_none());
    // Without the database's error text, which could name tables or roles.
    let error = widgets[1]["error"].as_str().unwrap();
    assert!(error.contains("could not be loaded"), "{error}");
    assert!(!error.contains("no_such_table"));
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn sharing_follows_workspace_roles(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool);
    let owner = register(&app, "owner@example.com").await;
    let ws = id(&create(&app, &owner, "/api/workspaces", json!({ "name": "Team" })).await);
    let mut members = Vec::new();
    for (email, role) in [
        ("editor@example.com", "editor"),
        ("viewer@example.com", "viewer"),
    ] {
        let (_, inv) = call(
            &app,
            Some(&owner),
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
        let token = register(&app, email).await;
        let (status, _) = call(
            &app,
            Some(&token),
            "POST",
            &format!("/api/invitations/{invite}/accept"),
            None,
        )
        .await;
        assert_eq!(status, 200);
        members.push(token);
    }
    let (editor, viewer) = (members[0].clone(), members[1].clone());
    let outsider = register(&app, "outsider@example.com").await;

    let mut conn = sample_connection("Team DB");
    conn["workspace_id"] = json!(ws);
    let conn = id(&create(&app, &owner, "/api/connections", conn).await);
    let query = create(
        &app,
        &owner,
        "/api/queries",
        json!({ "workspace_id": ws, "name": "Count", "connection_id": conn, "sql_content": "select 1 as one" }),
    )
    .await;
    let body = json!({ "kind": "query", "target_id": id(&query) });

    let (status, _) = call(
        &app,
        Some(&viewer),
        "POST",
        "/api/shares",
        Some(body.clone()),
    )
    .await;
    assert_eq!(status, 403);
    let (status, _) = call(
        &app,
        Some(&outsider),
        "POST",
        "/api/shares",
        Some(body.clone()),
    )
    .await;
    assert_eq!(status, 404);

    let by_owner = create(&app, &owner, "/api/shares", body.clone()).await;
    let by_editor = create(&app, &editor, "/api/shares", body).await;
    // Editors manage their own links; admins and owners manage all of them.
    let (status, _) = call(
        &app,
        Some(&editor),
        "POST",
        &format!("/api/shares/{}/revoke", id(&by_owner)),
        None,
    )
    .await;
    assert_eq!(status, 403);
    let (status, _) = call(
        &app,
        Some(&outsider),
        "POST",
        &format!("/api/shares/{}/revoke", id(&by_owner)),
        None,
    )
    .await;
    assert_eq!(status, 404);
    let (status, _) = call(
        &app,
        Some(&owner),
        "POST",
        &format!("/api/shares/{}/revoke", id(&by_editor)),
        None,
    )
    .await;
    assert_eq!(status, 200);
    // Everyone in the workspace can see which links exist.
    let (status, list) = call(
        &app,
        Some(&viewer),
        "GET",
        &format!("/api/shares?workspace_id={ws}"),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(list.as_array().unwrap().len(), 2);
}
