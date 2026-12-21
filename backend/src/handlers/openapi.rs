//! OpenAPI 3.1 description of the API for scripts and integrations.
//!
//! It documents the endpoints an API token is meant for: reading the
//! catalogue, running queries, the library, dashboards and schedules. A test
//! checks that every documented operation exists in the router.

use axum::Json;
use serde_json::{json, Value};

fn id_param(name: &str, description: &str) -> Value {
    json!({ "name": name, "in": "path", "required": true, "description": description, "schema": { "type": "string", "format": "uuid" } })
}

fn ok(schema: Value, description: &str) -> Value {
    json!({
        "200": { "description": description, "content": { "application/json": { "schema": schema } } },
        "401": { "$ref": "#/components/responses/Unauthorized" },
        "403": { "$ref": "#/components/responses/Forbidden" },
        "429": { "$ref": "#/components/responses/RateLimited" },
    })
}

fn r(name: &str) -> Value {
    json!({ "$ref": format!("#/components/schemas/{name}") })
}

fn list_of(name: &str) -> Value {
    json!({ "type": "array", "items": r(name) })
}

/// The document, built once per request (it is small).
pub fn document() -> Value {
    let workspace = json!({
        "name": "workspace_id", "in": "query", "required": false,
        "description": "Workspace to list; defaults to your personal workspace.",
        "schema": { "type": "string", "format": "uuid" }
    });
    let mut doc = json!({
        "openapi": "3.1.0",
        "info": {
            "title": "QueryLab API",
            "version": "1",
            "description": "Run SQL and read results from scripts and integrations. Authenticate with a personal API token from Settings → API tokens: `Authorization: Bearer ql_pat_…`. A token's scope limits it: `read` (GET requests), `query` (also run, explain, cancel and export queries, run dashboard widgets and ask the AI assistant) or `write` (everything except account security, tokens and access management). Requests with a token need no CSRF header. Errors share one envelope: `{\"error\": {\"code\", \"message\", \"details\"}}`."
        },
        "servers": [{ "url": "/" }],
        "security": [{ "token": [] }],
        "paths": {
            "/api/auth/me": {
                "get": { "summary": "The account the token belongs to", "tags": ["Account"], "responses": ok(r("User"), "The user") }
            },
            "/api/connections": {
                "get": { "summary": "Connections you can use", "tags": ["Catalogue"], "parameters": [workspace], "responses": ok(list_of("Connection"), "Connections (never their credentials)") }
            },
            "/api/connections/{id}/schemas": {
                "get": { "summary": "Schemas of a database", "tags": ["Catalogue"], "parameters": [id_param("id", "Connection")], "responses": ok(json!({ "type": "array", "items": { "type": "object" } }), "Schemas") }
            },
            "/api/connections/{id}/tables": {
                "get": { "summary": "Tables and views", "tags": ["Catalogue"], "parameters": [id_param("id", "Connection")], "responses": ok(json!({ "type": "array", "items": { "type": "object" } }), "Tables") }
            },
            "/api/connections/{id}/tables/{table}/columns": {
                "get": {
                    "summary": "Columns of a table", "tags": ["Catalogue"],
                    "parameters": [id_param("id", "Connection"), { "name": "table", "in": "path", "required": true, "description": "schema.table", "schema": { "type": "string" } }],
                    "responses": ok(json!({ "type": "array", "items": { "type": "object" } }), "Columns")
                }
            },
            "/api/query/execute": {
                "post": {
                    "summary": "Run a SQL statement", "tags": ["Queries"],
                    "description": "Runs inside a transaction: read-only connections (and members with read access) always run read-only. Needs the `query` scope.",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": r("ExecuteRequest") } } },
                    "responses": ok(r("QueryResult"), "The result")
                }
            },
            "/api/query/explain": {
                "post": {
                    "summary": "Explain a statement", "tags": ["Queries"],
                    "requestBody": { "required": true, "content": { "application/json": { "schema": { "type": "object", "required": ["connection_id", "query"], "properties": { "connection_id": { "type": "string", "format": "uuid" }, "query": { "type": "string" }, "analyze": { "type": "boolean" } } } } } },
                    "responses": ok(json!({ "type": "object" }), "The plan")
                }
            },
            "/api/query/{execution_id}/cancel": {
                "post": { "summary": "Cancel a running execution", "tags": ["Queries"], "parameters": [id_param("execution_id", "The execution_id sent with the query")], "responses": ok(json!({ "type": "object", "properties": { "cancelled": { "type": "boolean" } } }), "Whether it was cancelled") }
            },
            "/api/connections/{id}/exports": {
                "post": {
                    "summary": "Export a query result as a file", "tags": ["Queries"],
                    "parameters": [id_param("id", "Connection")],
                    "requestBody": { "required": true, "content": { "application/json": { "schema": { "type": "object", "required": ["format"], "properties": { "format": { "type": "string", "enum": ["csv", "json", "jsonl", "xlsx", "sql"] }, "query": { "type": "string" } } } } } },
                    "responses": { "200": { "description": "The file, streamed" } }
                }
            },
            "/api/queries": {
                "get": { "summary": "Saved queries", "tags": ["Library"], "parameters": [workspace], "responses": ok(list_of("SavedQuery"), "Saved queries") },
                "post": {
                    "summary": "Save a query (write scope)", "tags": ["Library"],
                    "requestBody": { "required": true, "content": { "application/json": { "schema": { "type": "object", "required": ["name", "sql_content"], "properties": { "name": { "type": "string" }, "sql_content": { "type": "string" }, "connection_id": { "type": "string", "format": "uuid" }, "description": { "type": "string" }, "tags": { "type": "array", "items": { "type": "string" } }, "workspace_id": { "type": "string", "format": "uuid" } } } } } },
                    "responses": ok(r("SavedQuery"), "The saved query")
                }
            },
            "/api/queries/{id}": {
                "get": { "summary": "A saved query", "tags": ["Library"], "parameters": [id_param("id", "Saved query")], "responses": ok(r("SavedQuery"), "The saved query") }
            },
            "/api/history": {
                "get": { "summary": "Your query history", "tags": ["Library"], "responses": ok(json!({ "type": "object", "properties": { "items": { "type": "array", "items": { "type": "object" } }, "next_cursor": { "type": ["string", "null"] } } }), "A page of history") }
            },
            "/api/dashboards": {
                "get": { "summary": "Dashboards", "tags": ["Dashboards"], "parameters": [workspace], "responses": ok(list_of("Dashboard"), "Dashboards") }
            },
            "/api/dashboards/{id}": {
                "get": { "summary": "A dashboard and its widgets", "tags": ["Dashboards"], "parameters": [id_param("id", "Dashboard")], "responses": ok(json!({ "type": "object" }), "The dashboard") }
            },
            "/api/dashboards/{id}/widgets/{widget_id}/run": {
                "post": { "summary": "Run a widget's saved query (read-only)", "tags": ["Dashboards"], "parameters": [id_param("id", "Dashboard"), id_param("widget_id", "Widget")], "responses": ok(r("QueryResult"), "The result") }
            },
            "/api/schedules": {
                "get": { "summary": "Scheduled queries", "tags": ["Schedules"], "parameters": [workspace], "responses": ok(json!({ "type": "array", "items": { "type": "object" } }), "Schedules (never their destination URLs)") }
            },
            "/api/schedules/{id}/run": {
                "post": { "summary": "Run and deliver a schedule now (write scope)", "tags": ["Schedules"], "parameters": [id_param("id", "Schedule")], "responses": ok(json!({ "type": "object" }), "The recorded run") }
            }
        },
        "components": {
            "securitySchemes": {
                "token": { "type": "http", "scheme": "bearer", "description": "A personal API token (ql_pat_…)" }
            },
            "responses": {
                "Unauthorized": { "description": "Missing, unknown, expired or revoked token", "content": { "application/json": { "schema": r("Error") } } },
                "Forbidden": { "description": "Outside the token's scope or your access", "content": { "application/json": { "schema": r("Error") } } },
                "RateLimited": { "description": "Too many requests; see Retry-After", "content": { "application/json": { "schema": r("Error") } } }
            },
            "schemas": {
                "Error": { "type": "object", "properties": { "error": { "type": "object", "properties": { "code": { "type": "string" }, "message": { "type": "string" }, "details": {} } } } },
                "User": { "type": "object", "properties": { "id": { "type": "string", "format": "uuid" }, "email": { "type": "string" }, "display_name": { "type": ["string", "null"] } } },
                "Connection": { "type": "object", "properties": { "id": { "type": "string", "format": "uuid" }, "name": { "type": "string" }, "host": { "type": "string" }, "port": { "type": "integer" }, "database": { "type": "string" }, "read_only": { "type": "boolean" }, "environment": { "type": "string" }, "access": { "type": "string", "enum": ["read", "write", "admin"] } } },
                "ExecuteRequest": { "type": "object", "required": ["connection_id", "query"], "properties": { "connection_id": { "type": "string", "format": "uuid" }, "query": { "type": "string", "description": "One SQL statement" }, "max_rows": { "type": "integer", "minimum": 1 }, "timeout_secs": { "type": "integer", "minimum": 1 }, "execution_id": { "type": "string", "format": "uuid", "description": "Choose one to be able to cancel" } } },
                "QueryResult": { "type": "object", "properties": { "columns": { "type": "array", "items": { "type": "object", "properties": { "name": { "type": "string" }, "type": { "type": "string" } } } }, "rows": { "type": "array", "items": { "type": "array", "items": {} } }, "row_count": { "type": "integer" }, "rows_affected": { "type": ["integer", "null"] }, "truncated": { "type": "boolean" }, "execution_time_ms": { "type": "integer" }, "command": { "type": ["string", "null"] } } },
                "SavedQuery": { "type": "object", "properties": { "id": { "type": "string", "format": "uuid" }, "name": { "type": "string" }, "description": { "type": ["string", "null"] }, "sql_content": { "type": "string" }, "connection_id": { "type": ["string", "null"], "format": "uuid" }, "tags": { "type": "array", "items": { "type": "string" } } } },
                "Dashboard": { "type": "object", "properties": { "id": { "type": "string", "format": "uuid" }, "name": { "type": "string" }, "description": { "type": ["string", "null"] }, "widget_count": { "type": "integer" } } }
            }
        }
    });
    let (paths, schemas) = assistant();
    for (section, extra) in [("paths", paths), ("components/schemas", schemas)] {
        let target = doc
            .pointer_mut(&format!("/{section}"))
            .and_then(Value::as_object_mut)
            .expect("document section");
        if let Value::Object(extra) = extra {
            target.extend(extra);
        }
    }
    doc
}

/// The AI assistant's paths and schemas. Kept apart from `document` so each
/// `json!` stays within the macro's recursion limit.
fn assistant() -> (Value, Value) {
    let explain_body = json!({ "type": "object", "required": ["connection_id", "sql"], "properties": { "connection_id": { "type": "string", "format": "uuid" }, "sql": { "type": "string", "maxLength": 51200 } } });
    let error = json!({ "type": "object", "required": ["message"], "properties": { "message": { "type": "string" }, "sqlstate": { "type": "string" }, "position": { "type": "integer" }, "detail": { "type": "string" }, "hint": { "type": "string" } } });
    let fix_body = json!({ "type": "object", "required": ["connection_id", "sql", "error"], "properties": { "connection_id": { "type": "string", "format": "uuid" }, "sql": { "type": "string", "maxLength": 51200 }, "error": error } });
    let paths = json!({
        "/api/assistant/explain": {
            "post": {
                "summary": "Explain a statement in plain language (AI assistant)", "tags": ["Assistant"],
                "description": "Sends the SQL and the schema of the tables it names to the server's model provider. Needs the assistant turned on for the connection's workspace and the `query` scope.",
                "requestBody": { "required": true, "content": { "application/json": { "schema": explain_body } } },
                "responses": ok(r("AssistantReply"), "The explanation")
            }
        },
        "/api/assistant/fix": {
            "post": {
                "summary": "Suggest a fix for a failed statement (AI assistant)", "tags": ["Assistant"],
                "description": "The suggestion is text only; nothing runs. Needs the `query` scope.",
                "requestBody": { "required": true, "content": { "application/json": { "schema": fix_body } } },
                "responses": ok(r("AssistantReply"), "The suggested fix")
            }
        }
    });
    let schemas = json!({
        "AssistantReply": { "type": "object", "properties": { "action": { "type": "string", "enum": ["explain", "fix"] }, "sql": { "type": "string", "description": "Suggested SQL; empty for Explain" }, "explanation": { "type": "string", "description": "Markdown" }, "assumptions": { "type": "array", "items": { "type": "string" } }, "warnings": { "type": "array", "items": { "type": "string" } }, "changes_data": { "type": "boolean" }, "provider": { "type": "string", "enum": ["gemini", "anthropic"] }, "model": { "type": "string" }, "usage": { "type": "object", "properties": { "input_tokens": { "type": "integer" }, "output_tokens": { "type": "integer" } } } } }
    });
    (paths, schemas)
}

/// Public: the API description.
pub async fn openapi() -> Json<Value> {
    Json(document())
}
