//! Phase 17a: the AI assistant's Explain and Fix, end to end against a
//! local server that speaks the Gemini API: workspace switches, schema
//! context, answer validation, the tier rule, quotas, rate limits, usage and
//! audit records.

mod common;

use std::sync::{Arc, Mutex};

use axum::{extract::State, http::StatusCode, routing::post, Json, Router};
use common::{api, register, sample_connection, send};
use querylab_api::config::{
    assistant::{AssistantProvider, Secret},
    Config, Environment,
};
use serde_json::{json, Value};
use sqlx::PgPool;

type Seen = Arc<Mutex<Vec<Value>>>;
type Queue = Arc<Mutex<Vec<(u16, Value)>>>;

/// A stand-in for the Gemini API: answers with the queued replies in order
/// and records each request body.
async fn gemini(replies: Vec<(u16, Value)>) -> (String, Seen) {
    let seen: Seen = Arc::default();
    let queue: Queue = Arc::new(Mutex::new(replies));
    let app = Router::new()
        .route(
            "/v1beta/{*rest}",
            post(
                |State((seen, queue)): State<(Seen, Queue)>, Json(body): Json<Value>| async move {
                    seen.lock().unwrap().push(body);
                    let (status, reply) = queue.lock().unwrap().remove(0);
                    (StatusCode::from_u16(status).unwrap(), Json(reply))
                },
            ),
        )
        .with_state((seen.clone(), queue));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), seen)
}

/// A Gemini reply that calls `submit_answer` with `args`.
fn submit(args: Value) -> (u16, Value) {
    (
        200,
        json!({
            "candidates": [{
                "content": { "role": "model", "parts": [
                    { "functionCall": { "id": "call-1", "name": "submit_answer", "args": args } }
                ]},
                "finishReason": "STOP"
            }],
            "usageMetadata": { "promptTokenCount": 100, "candidatesTokenCount": 40, "thoughtsTokenCount": 10 },
            "modelVersion": "gemini-3.8-flash"
        }),
    )
}

fn answer(sql: &str, explanation: &str) -> (u16, Value) {
    submit(json!({
        "sql": sql, "explanation": explanation, "assumptions": [], "warnings": [], "changes_data": false
    }))
}

fn enable(config: &mut Config, base: &str) {
    config.assistant.enabled = true;
    config.assistant.provider = AssistantProvider::Gemini;
    config.assistant.gemini_base_url = base.into();
    config.assistant.gemini_api_key = Some(Secret::new("test-key"));
}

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

/// Registers a user with a sample connection; returns (token, connection, personal workspace).
async fn setup(app: &Router, email: &str) -> (String, String, String) {
    let token = register(app, email).await;
    let (status, conn) = call(
        app,
        &token,
        "POST",
        "/api/connections",
        Some(sample_connection("Sample")),
    )
    .await;
    assert_eq!(status, 201, "{conn}");
    let (_, workspaces) = call(app, &token, "GET", "/api/workspaces", None).await;
    let personal = workspaces
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["personal"] == true)
        .expect("personal workspace");
    (
        token,
        conn["id"].as_str().unwrap().to_string(),
        personal["id"].as_str().unwrap().to_string(),
    )
}

async fn turn_on(app: &Router, token: &str, workspace: &str) {
    let (status, body) = call(
        app,
        token,
        "PUT",
        &format!("/api/workspaces/{workspace}/assistant"),
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(status, 200, "{body}");
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn explain_and_fix_go_through_the_provider(pool: PgPool) {
    let (base, seen) = gemini(vec![
        answer("", "Lists every **department** name."),
        // Fix: the first answer misses fields, so it is sent back once.
        submit(json!({ "sql": "select name from public.departments" })),
        answer(
            "select name from public.departments",
            "The table is `departments`, not `departmens`.",
        ),
    ])
    .await;
    let (app, _) = common::app_with_config(pool.clone(), |c| enable(c, &base));
    let (me, conn, workspace) = setup(&app, "assistant@example.com").await;

    let (_, options) = send(&app, api("GET", "/api/auth/options", None, None)).await;
    assert_eq!(options["assistant"], true);

    // Off in the workspace until an admin turns it on.
    let explain = json!({ "connection_id": conn, "sql": "select name from public.departments" });
    let (status, body) = call(
        &app,
        &me,
        "POST",
        "/api/assistant/explain",
        Some(explain.clone()),
    )
    .await;
    assert_eq!(status, 403, "{body}");
    assert!(body["error"]["message"]
        .as_str()
        .unwrap()
        .contains("not turned the AI assistant on"));
    let (_, settings) = call(
        &app,
        &me,
        "GET",
        &format!("/api/workspaces/{workspace}/assistant"),
        None,
    )
    .await;
    assert_eq!(settings["available"], false);
    assert_eq!(settings["can_manage"], true);
    assert_eq!(settings["provider"], "gemini");
    assert!(settings["data_notice"]
        .as_str()
        .unwrap()
        .contains("free tier"));
    let (status, _) = call(
        &app,
        &me,
        "PUT",
        &format!("/api/workspaces/{workspace}/assistant"),
        Some(json!({ "sample_values": true })),
    )
    .await;
    assert_eq!(status, 422, "sample values are not allowed by this server");
    turn_on(&app, &me, &workspace).await;

    // Explain: the schema of the named table goes with the SQL.
    let (status, reply) = call(&app, &me, "POST", "/api/assistant/explain", Some(explain)).await;
    assert_eq!(status, 200, "{reply}");
    assert_eq!(reply["action"], "explain");
    assert_eq!(reply["explanation"], "Lists every **department** name.");
    assert_eq!(reply["sql"], "");
    assert_eq!(reply["changes_data"], false);
    assert_eq!(reply["provider"], "gemini");
    assert_eq!(reply["model"], "gemini-3.8-flash");
    assert_eq!(
        reply["usage"],
        json!({ "input_tokens": 100, "output_tokens": 50 })
    );
    {
        let seen = seen.lock().unwrap();
        let prompt = seen[0]["contents"][0]["parts"][0]["text"].as_str().unwrap();
        assert!(prompt.contains("<sql>\nselect name from public.departments\n</sql>"));
        assert!(
            prompt.contains("public.departments (table): id integer"),
            "{prompt}"
        );
        assert!(
            !prompt.contains("sales.orders"),
            "only the named tables are described"
        );
        assert_eq!(
            seen[0]["toolConfig"]["functionCallingConfig"]["allowedFunctionNames"],
            json!(["submit_answer"])
        );
    }

    // Fix: an unknown table, so the other table names are listed too.
    let (status, reply) = call(
        &app,
        &me,
        "POST",
        "/api/assistant/fix",
        Some(json!({
            "connection_id": conn,
            "sql": "select name from public.departmens",
            "error": { "message": "relation \"public.departmens\" does not exist", "sqlstate": "42P01", "position": 18 }
        })),
    )
    .await;
    assert_eq!(status, 200, "{reply}");
    assert_eq!(reply["sql"], "select name from public.departments");
    assert_eq!(reply["usage"]["input_tokens"], 200, "both turns count");
    {
        let seen = seen.lock().unwrap();
        let prompt = seen[1]["contents"][0]["parts"][0]["text"].as_str().unwrap();
        assert!(prompt.contains("SQLSTATE: 42P01"));
        assert!(prompt.contains("Other tables and views in the database:"));
        assert!(prompt.contains("public.departments"));
        // The correction went back as a function response.
        let correction = &seen[2]["contents"][2]["parts"][0]["functionResponse"];
        assert_eq!(correction["name"], "submit_answer");
        assert!(correction["response"]["error"]
            .as_str()
            .unwrap()
            .contains("invalid"));
    }

    // Usage and audit, without prompts or answers.
    let (_, usage) = call(
        &app,
        &me,
        "GET",
        &format!("/api/assistant/usage?workspace_id={workspace}"),
        None,
    )
    .await;
    assert_eq!(usage["requests"], 2);
    assert_eq!(usage["tokens_used"], 450);
    assert_eq!(usage["warning"], false);
    let outcomes: Vec<String> =
        sqlx::query_scalar("SELECT outcome FROM assistant_usage ORDER BY created_at")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(outcomes, ["answered", "answered"]);
    let details: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_events WHERE action = 'assistant.requested' ORDER BY created_at",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(details.len(), 2);
    assert_eq!(details[1]["action"], "fix");
    assert!(details.iter().all(|d| d.get("sql").is_none()));
    assert!(!details[1].to_string().contains("departmens"));
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn provider_failures_and_refusals_are_reported(pool: PgPool) {
    let (base, _) = gemini(vec![
        (
            400,
            json!({ "error": { "message": "API key not valid. Please pass a valid API key." } }),
        ),
        (
            200,
            json!({ "promptFeedback": { "blockReason": "SAFETY" } }),
        ),
        (503, json!({ "error": { "message": "overloaded" } })),
        (503, json!({ "error": { "message": "still overloaded" } })),
    ])
    .await;
    let (app, _) = common::app_with_config(pool.clone(), |c| enable(c, &base));
    let (me, conn, workspace) = setup(&app, "failures@example.com").await;
    turn_on(&app, &me, &workspace).await;
    let explain = json!({ "connection_id": conn, "sql": "select 1" });

    let (status, body) = call(
        &app,
        &me,
        "POST",
        "/api/assistant/explain",
        Some(explain.clone()),
    )
    .await;
    assert_eq!(status, 503, "{body}");
    assert_eq!(body["error"]["code"], "assistant_unavailable");
    assert!(
        !body.to_string().contains("API key"),
        "provider details stay in the logs"
    );

    let (status, body) = call(
        &app,
        &me,
        "POST",
        "/api/assistant/explain",
        Some(explain.clone()),
    )
    .await;
    assert_eq!(status, 400, "{body}");
    assert!(body["error"]["message"]
        .as_str()
        .unwrap()
        .contains("declined"));

    // A transient failure is retried once.
    let (status, body) = call(&app, &me, "POST", "/api/assistant/explain", Some(explain)).await;
    assert_eq!(status, 503, "{body}");
    assert!(body["error"]["message"]
        .as_str()
        .unwrap()
        .contains("not responding"));

    let outcomes: Vec<String> =
        sqlx::query_scalar("SELECT outcome FROM assistant_usage ORDER BY created_at")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(outcomes, ["failed", "refused", "failed"]);
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn gates_tier_quotas_and_access(pool: PgPool) {
    // Server off: nothing reaches a provider.
    let (app, _) = common::app_with_pool(pool.clone());
    let (me, conn, _) = setup(&app, "off@example.com").await;
    let (_, options) = send(&app, api("GET", "/api/auth/options", None, None)).await;
    assert_eq!(options["assistant"], false);
    let (status, body) = call(
        &app,
        &me,
        "POST",
        "/api/assistant/explain",
        Some(json!({ "connection_id": conn, "sql": "select 1" })),
    )
    .await;
    assert_eq!(status, 403, "{body}");
    assert!(body["error"]["message"]
        .as_str()
        .unwrap()
        .contains("not set up"));

    // Production on the free tier: customers are refused, the demo is not.
    let (base, _) = gemini(vec![answer("", "One."), answer("", "Two.")]).await;
    let (app, _) = common::app_with_config(pool.clone(), |c| {
        enable(c, &base);
        c.environment = Environment::Production;
        c.assistant.demo_daily_requests = 1;
    });
    let (customer, conn, workspace) = setup(&app, "customer@example.com").await;
    let (_, settings) = call(
        &app,
        &customer,
        "GET",
        &format!("/api/workspaces/{workspace}/assistant"),
        None,
    )
    .await;
    assert_eq!(settings["available"], false);
    assert!(settings["unavailable_reason"]
        .as_str()
        .unwrap()
        .contains("free AI tier"));
    let (status, _) = call(
        &app,
        &customer,
        "PUT",
        &format!("/api/workspaces/{workspace}/assistant"),
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(
        status, 400,
        "the switch cannot be turned on for a tier that does not allow it"
    );
    let explain = json!({ "connection_id": conn, "sql": "select 1" });
    let (status, _) = call(
        &app,
        &customer,
        "POST",
        "/api/assistant/explain",
        Some(explain),
    )
    .await;
    assert_eq!(status, 403);

    let (demo, demo_conn, _) = setup(&app, "demo@example.com").await;
    sqlx::query("UPDATE users SET is_demo = true WHERE email = 'demo@example.com'")
        .execute(&pool)
        .await
        .unwrap();
    let demo_explain = json!({ "connection_id": demo_conn, "sql": "select 1" });
    let (status, body) = call(
        &app,
        &demo,
        "POST",
        "/api/assistant/explain",
        Some(demo_explain.clone()),
    )
    .await;
    assert_eq!(status, 200, "the demo needs no workspace switch: {body}");
    let (status, body) = call(
        &app,
        &demo,
        "POST",
        "/api/assistant/explain",
        Some(demo_explain),
    )
    .await;
    assert_eq!(status, 429, "{body}");
    assert_eq!(body["error"]["code"], "quota_exceeded");

    // The monthly token budget and the per-user rate limit.
    let (base, _) = gemini(vec![answer("", "One."), answer("", "Two.")]).await;
    let (app, _) = common::app_with_config(pool.clone(), |c| {
        enable(c, &base);
        c.assistant.monthly_tokens = 100;
    });
    let (me, conn, workspace) = setup(&app, "budget@example.com").await;
    turn_on(&app, &me, &workspace).await;
    let explain = json!({ "connection_id": conn, "sql": "select 1" });
    let (status, _) = call(
        &app,
        &me,
        "POST",
        "/api/assistant/explain",
        Some(explain.clone()),
    )
    .await;
    assert_eq!(status, 200);
    let (_, usage) = call(&app, &me, "GET", "/api/assistant/usage", None).await;
    assert_eq!(usage["warning"], true);
    assert_eq!(usage["percent_used"], 100.0);
    let (status, body) = call(&app, &me, "POST", "/api/assistant/explain", Some(explain)).await;
    assert_eq!(status, 429, "{body}");
    assert_eq!(body["error"]["code"], "quota_exceeded");

    let (base, _) = gemini(vec![answer("", "One.")]).await;
    let (app, _) = common::app_with_config(pool.clone(), |c| {
        enable(c, &base);
        c.assistant.rate_limit_per_minute = 1;
    });
    let (me, conn, workspace) = setup(&app, "limited@example.com").await;
    turn_on(&app, &me, &workspace).await;
    let explain = json!({ "connection_id": conn, "sql": "select 1" });
    let (status, _) = call(
        &app,
        &me,
        "POST",
        "/api/assistant/explain",
        Some(explain.clone()),
    )
    .await;
    assert_eq!(status, 200);
    let (status, body) = call(
        &app,
        &me,
        "POST",
        "/api/assistant/explain",
        Some(explain.clone()),
    )
    .await;
    assert_eq!(status, 429, "{body}");
    assert_eq!(body["error"]["code"], "rate_limited");

    // Someone else's connection is not found; their workspace switch is not theirs to change.
    let (stranger, _, _) = setup(&app, "stranger@example.com").await;
    let (status, _) = call(
        &app,
        &stranger,
        "POST",
        "/api/assistant/fix",
        Some(json!({
            "connection_id": conn, "sql": "select 1", "error": { "message": "boom" }
        })),
    )
    .await;
    assert_eq!(status, 404);
    let (status, _) = call(
        &app,
        &stranger,
        "PUT",
        &format!("/api/workspaces/{workspace}/assistant"),
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_eq!(status, 404);
}

/// How the routing mock treats one model. (Timing, with models that hang,
/// is covered by the unit tests in `services::assistant`.)
#[derive(Clone, Copy)]
enum Model {
    Overloaded,
    Answers,
}

type Calls = Arc<Mutex<Vec<String>>>;
type Models = Arc<Vec<(&'static str, Model)>>;

/// A Gemini stand-in that behaves per model (the model is in the URL) and
/// records the order in which models were called.
async fn gemini_by_model(models: Vec<(&'static str, Model)>) -> (String, Calls) {
    let calls: Calls = Arc::default();
    let state = (calls.clone(), Arc::new(models));
    let app = Router::new()
        .route(
            "/v1beta/models/{call}",
            post(
                |State((calls, models)): State<(Calls, Models)>,
                 axum::extract::Path(call): axum::extract::Path<String>| async move {
                    let model = call.trim_end_matches(":generateContent").to_string();
                    calls.lock().unwrap().push(model.clone());
                    let behaviour = models
                        .iter()
                        .find(|(name, _)| *name == model)
                        .map(|(_, b)| *b)
                        .unwrap_or(Model::Overloaded);
                    match behaviour {
                        Model::Overloaded => (
                            StatusCode::SERVICE_UNAVAILABLE,
                            Json(json!({ "error": { "code": 503, "message": "This model is currently experiencing high demand.", "status": "UNAVAILABLE" } })),
                        ),
                        Model::Answers => {
                            let (_, mut reply) = answer("", "Returns one row.");
                            reply["modelVersion"] = json!(model);
                            (StatusCode::OK, Json(reply))
                        }
                    }
                },
            ),
        )
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), calls)
}

#[sqlx::test(migrator = "querylab_api::database::MIGRATOR")]
#[ignore = "requires DATABASE_URL and the sample database"]
async fn an_overloaded_model_falls_back(pool: PgPool) {
    const MAIN: &str = "gemini-3.8-flash";
    const LITE: &str = "gemini-3.5-flash-lite";
    let explain = |conn: &str| json!({ "connection_id": conn, "sql": "select 1" });

    // The fallback answers, and the reply says which model did.
    let (base, calls) =
        gemini_by_model(vec![(MAIN, Model::Overloaded), (LITE, Model::Answers)]).await;
    let (app, _) = common::app_with_config(pool.clone(), |c| {
        enable(c, &base);
        c.assistant.fallback_model = Some(LITE.into());
    });
    let (me, conn, workspace) = setup(&app, "fallback@example.com").await;
    turn_on(&app, &me, &workspace).await;
    let (status, body) = call(
        &app,
        &me,
        "POST",
        "/api/assistant/explain",
        Some(explain(&conn)),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["model"], LITE);
    assert_eq!(
        *calls.lock().unwrap(),
        vec![MAIN.to_string(), LITE.to_string()]
    );
    let model: String = sqlx::query_scalar("SELECT model FROM assistant_usage")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        model, LITE,
        "usage is recorded against the model that answered"
    );
}
