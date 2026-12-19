//! Phase 12: charts and dashboards — CRUD, widgets that run saved queries
//! read-only, permissions in a team workspace and the demo example.

mod common;

use axum::Router;
use common::{api, register, sample_connection, send, send_full, session_token};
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

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn dashboards_chart_saved_queries(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool);
    let token = register(&app, "analyst@example.com").await;
    let conn = id(&create(
        &app,
        &token,
        "/api/connections",
        sample_connection("Sample"),
    )
    .await);
    let query = create(
        &app,
        &token,
        "/api/queries",
        json!({
            "name": "Orders by status", "connection_id": conn,
            "sql_content": "select status, count(*) as orders from sales.orders group by status order by status",
        }),
    )
    .await;
    let other = create(
        &app,
        &token,
        "/api/queries",
        json!({ "name": "Departments", "connection_id": conn, "sql_content": "select name from public.departments" }),
    )
    .await;

    let dashboard = create(
        &app,
        &token,
        "/api/dashboards",
        json!({ "name": "Sales", "description": "Weekly numbers", "refresh_seconds": 300 }),
    )
    .await;
    assert_eq!(dashboard["can_edit"], true);
    assert_eq!(dashboard["widgets"], json!([]));
    let d = id(&dashboard);

    // Invalid charts and foreign queries are refused.
    let (status, body) = call(
        &app,
        &token,
        "POST",
        &format!("/api/dashboards/{d}/widgets"),
        Some(json!({ "saved_query_id": id(&query), "title": "x", "chart": { "kind": "pie", "x": "status", "y": ["a", "b"] } })),
    )
    .await;
    assert_eq!(status, 422, "{body}");
    let (status, _) = call(
        &app,
        &token,
        "POST",
        &format!("/api/dashboards/{d}/widgets"),
        Some(json!({ "saved_query_id": uuid::Uuid::new_v4(), "title": "x", "chart": { "kind": "table" } })),
    )
    .await;
    assert_eq!(status, 404);

    let pie = create(
        &app,
        &token,
        &format!("/api/dashboards/{d}/widgets"),
        json!({
            "saved_query_id": id(&query), "title": "Orders by status",
            "chart": { "kind": "pie", "x": "status", "y": ["orders"] }, "width": 2,
        }),
    )
    .await;
    assert_eq!(pie["query_name"], "Orders by status");
    assert_eq!(pie["connection_id"], conn.as_str());
    assert_eq!(pie["position"], 0);
    let table = create(
        &app,
        &token,
        &format!("/api/dashboards/{d}/widgets"),
        json!({ "saved_query_id": id(&other), "title": "Departments", "chart": { "kind": "table" }, "width": 4, "height": 1 }),
    )
    .await;
    assert_eq!(table["position"], 1);

    // Running a widget runs its saved query.
    let (status, result) = call(
        &app,
        &token,
        "POST",
        &format!("/api/dashboards/{d}/widgets/{}/run", id(&pie)),
        None,
    )
    .await;
    assert_eq!(status, 200, "{result}");
    assert_eq!(result["columns"][0]["name"], "status");
    assert_eq!(result["row_count"], 4);
    // Dashboard runs stay out of the query history.
    let (_, history) = call(&app, &token, "GET", "/api/history", None).await;
    assert_eq!(history["items"].as_array().unwrap().len(), 0);

    // Edit, reorder and list.
    let (status, updated) = call(
        &app,
        &token,
        "PUT",
        &format!("/api/dashboards/{d}/widgets/{}", id(&pie)),
        Some(json!({ "title": "Status mix", "chart": { "kind": "bar", "x": "status", "y": ["orders"], "horizontal": true }, "height": 3 })),
    )
    .await;
    assert_eq!(status, 200, "{updated}");
    assert_eq!(updated["chart"]["kind"], "bar");
    assert_eq!(updated["chart"]["horizontal"], true);
    assert_eq!(updated["height"], 3);
    assert_eq!(updated["width"], 2);
    let (status, detail) = call(
        &app,
        &token,
        "PUT",
        &format!("/api/dashboards/{d}/layout"),
        Some(json!({ "widgets": [id(&table), id(&pie)] })),
    )
    .await;
    assert_eq!(status, 200, "{detail}");
    let order: Vec<&str> = detail["widgets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["title"].as_str().unwrap())
        .collect();
    assert_eq!(order, ["Departments", "Status mix"]);
    let (_, list) = call(&app, &token, "GET", "/api/dashboards", None).await;
    assert_eq!(list[0]["name"], "Sales");
    assert_eq!(list[0]["widget_count"], 2);

    let (status, renamed) = call(
        &app,
        &token,
        "PUT",
        &format!("/api/dashboards/{d}"),
        Some(json!({ "name": "Sales (weekly)", "refresh_seconds": null })),
    )
    .await;
    assert_eq!(status, 200, "{renamed}");
    assert_eq!(renamed["name"], "Sales (weekly)");
    assert_eq!(renamed["refresh_seconds"], Value::Null);
    assert_eq!(renamed["description"], "Weekly numbers");

    // Deleting a saved query removes its widgets.
    let (status, _) = call(
        &app,
        &token,
        "DELETE",
        &format!("/api/queries/{}", id(&other)),
        None,
    )
    .await;
    assert_eq!(status, 204);
    let (_, detail) = call(&app, &token, "GET", &format!("/api/dashboards/{d}"), None).await;
    assert_eq!(detail["widgets"].as_array().unwrap().len(), 1);

    let (status, _) = call(
        &app,
        &token,
        "DELETE",
        &format!("/api/dashboards/{d}/widgets/{}", id(&pie)),
        None,
    )
    .await;
    assert_eq!(status, 204);
    let (status, _) = call(
        &app,
        &token,
        "DELETE",
        &format!("/api/dashboards/{d}"),
        None,
    )
    .await;
    assert_eq!(status, 204);
    let (status, _) = call(&app, &token, "GET", &format!("/api/dashboards/{d}"), None).await;
    assert_eq!(status, 404);
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn widgets_run_read_only_and_follow_workspace_roles(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool);
    let owner = register(&app, "owner@example.com").await;
    let ws = id(&create(
        &app,
        &owner,
        "/api/workspaces",
        json!({ "name": "Data team" }),
    )
    .await);
    let (status, inv) = call(
        &app,
        &owner,
        "POST",
        &format!("/api/workspaces/{ws}/invitations"),
        Some(json!({ "email": "viewer@example.com", "role": "viewer" })),
    )
    .await;
    assert_eq!(status, 201, "{inv}");
    let invite = inv["link"]
        .as_str()
        .unwrap()
        .split("token=")
        .nth(1)
        .unwrap()
        .to_string();
    let viewer = register(&app, "viewer@example.com").await;
    let (status, _) = call(
        &app,
        &viewer,
        "POST",
        &format!("/api/invitations/{invite}/accept"),
        None,
    )
    .await;
    assert_eq!(status, 200);
    let outsider = register(&app, "outsider@example.com").await;

    // A read-write connection: widgets still run read-only.
    let mut rw = sample_connection("Owner");
    rw["username"] = json!("sample_owner");
    rw["password"] = json!("sample_owner");
    rw["read_only"] = json!(false);
    rw["workspace_id"] = json!(ws);
    let conn = id(&create(&app, &owner, "/api/connections", rw).await);
    let ok = create(
        &app,
        &owner,
        "/api/queries",
        json!({ "workspace_id": ws, "name": "Count", "connection_id": conn, "sql_content": "select count(*) as n from public.employees" }),
    )
    .await;
    let write = create(
        &app,
        &owner,
        "/api/queries",
        json!({ "workspace_id": ws, "name": "Sneaky", "connection_id": conn, "sql_content": "create table public.from_dashboard (i int)" }),
    )
    .await;
    let d = id(&create(
        &app,
        &owner,
        "/api/dashboards",
        json!({ "workspace_id": ws, "name": "Team board" }),
    )
    .await);
    let kpi = id(&create(
        &app,
        &owner,
        &format!("/api/dashboards/{d}/widgets"),
        json!({ "saved_query_id": id(&ok), "title": "Employees", "chart": { "kind": "number", "y": ["n"] } }),
    )
    .await);
    let sneaky = id(&create(
        &app,
        &owner,
        &format!("/api/dashboards/{d}/widgets"),
        json!({ "saved_query_id": id(&write), "title": "Sneaky", "chart": { "kind": "table" } }),
    )
    .await);

    let (status, body) = call(
        &app,
        &owner,
        "POST",
        &format!("/api/dashboards/{d}/widgets/{sneaky}/run"),
        None,
    )
    .await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["error"]["details"]["sqlstate"], "25006");

    // Viewers see and run dashboards but cannot change them.
    let (status, detail) = call(&app, &viewer, "GET", &format!("/api/dashboards/{d}"), None).await;
    assert_eq!(status, 200);
    assert_eq!(detail["can_edit"], false);
    let (_, list) = call(
        &app,
        &viewer,
        "GET",
        &format!("/api/dashboards?workspace_id={ws}"),
        None,
    )
    .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    let (status, result) = call(
        &app,
        &viewer,
        "POST",
        &format!("/api/dashboards/{d}/widgets/{kpi}/run"),
        None,
    )
    .await;
    assert_eq!(status, 200, "{result}");
    for (method, path, body) in [
        (
            "POST",
            "/api/dashboards".to_string(),
            Some(json!({ "workspace_id": ws, "name": "Mine" })),
        ),
        (
            "PUT",
            format!("/api/dashboards/{d}"),
            Some(json!({ "name": "Renamed" })),
        ),
        ("DELETE", format!("/api/dashboards/{d}/widgets/{kpi}"), None),
        ("DELETE", format!("/api/dashboards/{d}"), None),
    ] {
        let (status, body) = call(&app, &viewer, method, &path, body).await;
        assert_eq!(status, 403, "{method} {path}: {body}");
    }

    // Outsiders cannot even tell the dashboard exists.
    for (method, path) in [
        ("GET", format!("/api/dashboards/{d}")),
        ("POST", format!("/api/dashboards/{d}/widgets/{kpi}/run")),
        ("DELETE", format!("/api/dashboards/{d}")),
    ] {
        let (status, _) = call(&app, &outsider, method, &path, None).await;
        assert_eq!(status, 404, "{method} {path}");
    }
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn the_demo_comes_with_a_working_dashboard(pool: PgPool) {
    let (app, _) = common::app_with_pool(pool.clone());
    let token = register(&app, "demo@example.com").await;
    create(
        &app,
        &token,
        "/api/connections",
        sample_connection("Demo DB"),
    )
    .await;
    sqlx::query("UPDATE users SET is_demo = true WHERE email = 'demo@example.com'")
        .execute(&pool)
        .await
        .unwrap();
    let (_, headers, _) = send_full(&app, api("POST", "/api/auth/demo", None, None)).await;
    let demo = session_token(&headers).unwrap();

    let (_, list) = call(&app, &demo, "GET", "/api/dashboards", None).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["name"], "Sales overview");
    let d = id(&list[0]);
    let (_, detail) = call(&app, &demo, "GET", &format!("/api/dashboards/{d}"), None).await;
    let widgets = detail["widgets"].as_array().unwrap();
    assert_eq!(widgets.len(), 5);
    for w in widgets {
        let (status, body) = call(
            &app,
            &demo,
            "POST",
            &format!("/api/dashboards/{d}/widgets/{}/run", id(w)),
            None,
        )
        .await;
        assert_eq!(status, 200, "{}: {body}", w["title"]);
        // Every configured column exists in the result.
        let columns: Vec<&str> = body["columns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap())
            .collect();
        let chart = &w["chart"];
        for c in chart["x"].as_str().into_iter().chain(
            chart["y"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap()),
        ) {
            assert!(
                columns.contains(&c),
                "{}: {c} not in {columns:?}",
                w["title"]
            );
        }
    }
    // Demo visitors may build charts but not rearrange the shared example.
    let (status, _) = call(&app, &demo, "DELETE", &format!("/api/dashboards/{d}"), None).await;
    assert_eq!(status, 403);
}
