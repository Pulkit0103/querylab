//! Google Gemini adapter: the `generateContent` REST method through reqwest
//! (Google publishes no Rust SDK).
//!
//! * Tools are `functionDeclarations` with a JSON Schema
//!   (`parametersJsonSchema`); a required tool is enforced with
//!   `functionCallingConfig.mode = ANY` and `allowedFunctionNames`.
//! * The model's content is appended to the conversation unchanged, so the
//!   thought signatures Gemini attaches to function calls go back with it.
//! * Tool results are `functionResponse` parts in a `user` turn, matched by
//!   call id.

use std::time::Duration;

use serde_json::{json, Value};

use crate::config::{
    assistant::{AssistantConfig, Effort},
    ConfigError,
};

use super::provider::{Finish, ProviderError, ToolCall, ToolResult, Turn, TurnRequest, Usage};

/// Longest provider error message passed on to logs.
const MAX_ERROR_CHARS: usize = 300;

#[derive(Clone)]
pub struct GeminiClient {
    http: reqwest::Client,
    base_url: String,
    api_version: String,
    api_key: String,
}

impl GeminiClient {
    pub fn new(config: &AssistantConfig) -> Result<Self, ConfigError> {
        let api_key = config
            .gemini_api_key
            .as_ref()
            .ok_or(ConfigError::Missing("GEMINI_API_KEY"))?
            .expose()
            .to_string();
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| ConfigError::Invalid {
                name: "GEMINI_BASE_URL",
                reason: e.to_string(),
            })?;
        Ok(Self {
            http,
            base_url: config.gemini_base_url.clone(),
            api_version: config.gemini_api_version.clone(),
            api_key,
        })
    }

    fn url(&self, model: &str) -> String {
        format!(
            "{}/{}/models/{}:generateContent",
            self.base_url, self.api_version, model
        )
    }

    pub async fn turn(
        &self,
        conversation: &mut Conversation,
        request: &TurnRequest<'_>,
    ) -> Result<Turn, ProviderError> {
        let body = request_body(&conversation.contents, request);
        let response = self
            .http
            .post(self.url(request.model))
            .header("x-goog-api-key", &self.api_key)
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                ProviderError::Unavailable(if e.is_timeout() {
                    "request timed out".into()
                } else {
                    "could not reach the Gemini API".into()
                })
            })?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|_| ProviderError::Unavailable("response was cut off".into()))?;
        let payload: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(error_from(status.as_u16(), &payload));
        }
        let turn = parse_response(&payload, request.model)?;
        if let Some(content) = payload
            .pointer("/candidates/0/content")
            .filter(|c| c.get("parts").is_some())
        {
            conversation.contents.push(content.clone());
        }
        conversation.pending = turn.calls.clone();
        Ok(turn)
    }
}

/// The conversation as Gemini `contents`.
#[derive(Debug, Clone)]
pub struct Conversation {
    contents: Vec<Value>,
    pending: Vec<ToolCall>,
}

impl Conversation {
    pub fn new(user_text: &str) -> Self {
        Self {
            contents: vec![json!({ "role": "user", "parts": [{ "text": user_text }] })],
            pending: Vec::new(),
        }
    }

    pub fn add_user_text(&mut self, text: &str) {
        self.contents
            .push(json!({ "role": "user", "parts": [{ "text": text }] }));
    }

    pub fn add_tool_results(&mut self, results: Vec<ToolResult>) {
        let parts: Vec<Value> = results
            .into_iter()
            .map(|r| {
                let response = if r.is_error {
                    json!({ "error": r.content })
                } else {
                    json!({ "result": r.content })
                };
                let mut call = json!({ "name": r.name, "response": response });
                // Ids are echoed only when the model sent one.
                if !r.call_id.is_empty() {
                    call["id"] = Value::String(r.call_id);
                }
                json!({ "functionResponse": call })
            })
            .collect();
        if !parts.is_empty() {
            self.contents
                .push(json!({ "role": "user", "parts": parts }));
        }
        self.pending.clear();
    }

    #[cfg(test)]
    pub(crate) fn contents(&self) -> &[Value] {
        &self.contents
    }
}

fn thinking_level(effort: Effort) -> &'static str {
    match effort {
        Effort::Low => "LOW",
        Effort::Medium => "MEDIUM",
        Effort::High => "HIGH",
    }
}

fn request_body(contents: &[Value], request: &TurnRequest<'_>) -> Value {
    let declarations: Vec<Value> = request
        .tools
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "description": t.description,
                "parametersJsonSchema": t.schema,
            })
        })
        .collect();
    let mut body = json!({
        "systemInstruction": { "parts": [{ "text": request.system }] },
        "contents": contents,
        "generationConfig": {
            "maxOutputTokens": request.max_output_tokens,
            "thinkingConfig": { "thinkingLevel": thinking_level(request.effort) },
        },
    });
    if !declarations.is_empty() {
        body["tools"] = json!([{ "functionDeclarations": declarations }]);
        body["toolConfig"] = match request.require_tool {
            Some(name) => json!({
                "functionCallingConfig": { "mode": "ANY", "allowedFunctionNames": [name] }
            }),
            None => json!({ "functionCallingConfig": { "mode": "AUTO" } }),
        };
    }
    body
}

fn int(v: &Value, pointer: &str) -> i64 {
    v.pointer(pointer).and_then(Value::as_i64).unwrap_or(0)
}

fn parse_response(payload: &Value, requested_model: &str) -> Result<Turn, ProviderError> {
    let usage = Usage {
        input: int(payload, "/usageMetadata/promptTokenCount"),
        // Gemini counts thinking separately from the visible answer.
        output: int(payload, "/usageMetadata/candidatesTokenCount")
            + int(payload, "/usageMetadata/thoughtsTokenCount"),
        cached: int(payload, "/usageMetadata/cachedContentTokenCount"),
        thinking: int(payload, "/usageMetadata/thoughtsTokenCount"),
    };
    let model = payload
        .get("modelVersion")
        .and_then(Value::as_str)
        .unwrap_or(requested_model)
        .to_string();
    // A blocked prompt has no candidates.
    if payload.pointer("/promptFeedback/blockReason").is_some() {
        return Ok(Turn {
            text: String::new(),
            calls: Vec::new(),
            finish: Finish::Refused,
            usage,
            model,
        });
    }
    let Some(candidate) = payload.pointer("/candidates/0") else {
        return Err(ProviderError::Unavailable(
            "the Gemini API returned no answer".into(),
        ));
    };
    let mut text = String::new();
    let mut calls = Vec::new();
    for part in candidate
        .pointer("/content/parts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        // Thought summaries are not part of the answer.
        if part.get("thought").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        if let Some(t) = part.get("text").and_then(Value::as_str) {
            text.push_str(t);
        }
        if let Some(call) = part.get("functionCall") {
            calls.push(ToolCall {
                id: call
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                name: call
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                args: call.get("args").cloned().unwrap_or_else(|| json!({})),
            });
        }
    }
    let reason = candidate
        .get("finishReason")
        .and_then(Value::as_str)
        .unwrap_or("STOP");
    let finish = match reason {
        "MAX_TOKENS" => Finish::MaxTokens,
        "SAFETY" | "RECITATION" | "BLOCKLIST" | "PROHIBITED_CONTENT" | "SPII" | "LANGUAGE"
        | "IMAGE_SAFETY" => Finish::Refused,
        _ if !calls.is_empty() => Finish::ToolCalls,
        _ => Finish::Done,
    };
    Ok(Turn {
        text,
        calls,
        finish,
        usage,
        model,
    })
}

/// Maps an HTTP error to a provider error. The key is never in the body.
fn error_from(status: u16, payload: &Value) -> ProviderError {
    let message: String = payload
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap_or("no details")
        .chars()
        .take(MAX_ERROR_CHARS)
        .collect();
    match status {
        429 => ProviderError::RateLimited {
            retry_after: retry_delay(payload),
        },
        500..=599 => ProviderError::Unavailable(format!("HTTP {status}: {message}")),
        _ => ProviderError::Rejected(format!("HTTP {status}: {message}")),
    }
}

/// `RetryInfo.retryDelay` (for example `"7s"` or `"0.5s"`) from the error details.
fn retry_delay(payload: &Value) -> Option<Duration> {
    payload
        .pointer("/error/details")?
        .as_array()?
        .iter()
        .find_map(|d| d.get("retryDelay").and_then(Value::as_str))
        .and_then(|s| s.strip_suffix('s'))
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|s| s.is_finite() && *s >= 0.0)
        .map(Duration::from_secs_f64)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::{extract::State, http::HeaderMap, routing::post, Json, Router};

    use super::*;
    use crate::{
        config::assistant::{AssistantProvider, Secret},
        services::assistant::provider::ToolSpec,
    };

    type Seen = Arc<Mutex<Vec<(String, Value)>>>;
    type Queue = Arc<Mutex<Vec<(u16, Value)>>>;

    /// A local server that answers with `replies` in order and records requests.
    async fn mock(replies: Vec<(u16, Value)>) -> (String, Seen) {
        let seen: Seen = Arc::default();
        let queue: Queue = Arc::new(Mutex::new(replies));
        let app = Router::new()
            .route(
                "/{version}/{*rest}",
                post(
                    |State((seen, queue)): State<(Seen, Queue)>,
                     headers: HeaderMap,
                     uri: axum::http::Uri,
                     Json(body): Json<Value>| async move {
                        let key = headers
                            .get("x-goog-api-key")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or_default()
                            .to_string();
                        seen.lock()
                            .unwrap()
                            .push((format!("{uri} key={key}"), body));
                        let (status, reply) = queue.lock().unwrap().remove(0);
                        (
                            axum::http::StatusCode::from_u16(status).unwrap(),
                            Json(reply),
                        )
                    },
                ),
            )
            .with_state((seen.clone(), queue));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (format!("http://{addr}"), seen)
    }

    fn client(base: &str) -> GeminiClient {
        let mut config = AssistantConfig::disabled();
        config.provider = AssistantProvider::Gemini;
        config.gemini_base_url = base.into();
        config.gemini_api_key = Some(Secret::new("test-key"));
        GeminiClient::new(&config).unwrap()
    }

    fn tools() -> Vec<ToolSpec> {
        vec![ToolSpec {
            name: "submit_answer",
            description: "Submit the answer.",
            schema: json!({
                "type": "object",
                "properties": { "sql": { "type": "string" } },
                "required": ["sql"],
                "additionalProperties": false
            }),
        }]
    }

    fn request<'a>(tools: &'a [ToolSpec]) -> TurnRequest<'a> {
        TurnRequest {
            system: "You explain SQL.",
            tools,
            model: "gemini-3.8-flash",
            effort: Effort::Low,
            max_output_tokens: 1024,
            require_tool: Some("submit_answer"),
        }
    }

    #[tokio::test]
    async fn sends_tools_and_maps_a_function_call() {
        let (base, seen) = mock(vec![(
            200,
            json!({
                "candidates": [{
                    "content": { "role": "model", "parts": [
                        { "text": "thinking...", "thought": true },
                        { "functionCall": { "id": "c1", "name": "submit_answer", "args": { "sql": "select 1" } },
                          "thoughtSignature": "sig" }
                    ]},
                    "finishReason": "STOP"
                }],
                "usageMetadata": { "promptTokenCount": 120, "candidatesTokenCount": 30,
                                   "thoughtsTokenCount": 12, "cachedContentTokenCount": 100 },
                "modelVersion": "gemini-3.8-flash"
            }),
        )])
        .await;
        let gemini = client(&base);
        let tools = tools();
        let mut conv = Conversation::new("Explain select 1");
        let turn = gemini.turn(&mut conv, &request(&tools)).await.unwrap();

        assert_eq!(turn.finish, Finish::ToolCalls);
        assert_eq!(turn.text, "");
        assert_eq!(
            turn.calls,
            vec![ToolCall {
                id: "c1".into(),
                name: "submit_answer".into(),
                args: json!({ "sql": "select 1" })
            }]
        );
        assert_eq!(
            turn.usage,
            Usage {
                input: 120,
                output: 42,
                cached: 100,
                thinking: 12
            }
        );

        let seen = seen.lock().unwrap();
        let (target, body) = &seen[0];
        assert!(
            target.starts_with("/v1beta/models/gemini-3.8-flash:generateContent"),
            "{target}"
        );
        assert!(target.ends_with("key=test-key"));
        assert_eq!(
            body["systemInstruction"]["parts"][0]["text"],
            "You explain SQL."
        );
        assert_eq!(
            body["tools"][0]["functionDeclarations"][0]["name"],
            "submit_answer"
        );
        assert_eq!(
            body["toolConfig"]["functionCallingConfig"],
            json!({ "mode": "ANY", "allowedFunctionNames": ["submit_answer"] })
        );
        assert_eq!(
            body["generationConfig"]["thinkingConfig"]["thinkingLevel"],
            "LOW"
        );
        // The model's content (with its signature) is kept for the next turn.
        assert_eq!(conv.contents().len(), 2);
        assert_eq!(conv.contents()[1]["parts"][1]["thoughtSignature"], "sig");
    }

    #[tokio::test]
    async fn tool_results_go_back_as_function_responses() {
        let (base, seen) = mock(vec![
            (
                200,
                json!({ "candidates": [{ "content": { "role": "model", "parts": [
                    { "functionCall": { "id": "c1", "name": "submit_answer", "args": {} } }
                ]}, "finishReason": "STOP" }] }),
            ),
            (
                200,
                json!({ "candidates": [{ "content": { "role": "model", "parts": [
                    { "text": "Done." }
                ]}, "finishReason": "STOP" }] }),
            ),
        ])
        .await;
        let gemini = client(&base);
        let tools = tools();
        let mut conv = Conversation::new("q");
        gemini.turn(&mut conv, &request(&tools)).await.unwrap();
        conv.add_tool_results(vec![ToolResult {
            call_id: "c1".into(),
            name: "submit_answer".into(),
            content: json!("sql is required"),
            is_error: true,
        }]);
        let turn = gemini.turn(&mut conv, &request(&tools)).await.unwrap();
        assert_eq!(turn.finish, Finish::Done);
        assert_eq!(turn.text, "Done.");
        let body = &seen.lock().unwrap()[1].1;
        let contents = body["contents"].as_array().unwrap();
        assert_eq!(contents.len(), 3);
        assert_eq!(contents[2]["role"], "user");
        assert_eq!(
            contents[2]["parts"][0]["functionResponse"],
            json!({ "id": "c1", "name": "submit_answer", "response": { "error": "sql is required" } })
        );
    }

    #[tokio::test]
    async fn maps_blocks_limits_and_errors() {
        let (base, _) = mock(vec![
            (200, json!({ "promptFeedback": { "blockReason": "SAFETY" } })),
            (
                200,
                json!({ "candidates": [{ "content": { "role": "model", "parts": [{ "text": "par" }] },
                                         "finishReason": "MAX_TOKENS" }] }),
            ),
            (
                200,
                json!({ "candidates": [{ "finishReason": "SAFETY" }] }),
            ),
            (
                429,
                json!({ "error": { "code": 429, "message": "Resource exhausted", "details": [
                    { "@type": "type.googleapis.com/google.rpc.RetryInfo", "retryDelay": "7s" }
                ]}}),
            ),
            (503, json!({ "error": { "message": "overloaded" } })),
            (400, json!({ "error": { "message": "API key not valid" } })),
        ])
        .await;
        let gemini = client(&base);
        let tools = tools();
        let req = request(&tools);
        let mut conv = Conversation::new("q");
        assert_eq!(
            gemini.turn(&mut conv, &req).await.unwrap().finish,
            Finish::Refused
        );
        let cut = gemini.turn(&mut conv, &req).await.unwrap();
        assert_eq!((cut.finish, cut.text.as_str()), (Finish::MaxTokens, "par"));
        assert_eq!(
            gemini.turn(&mut conv, &req).await.unwrap().finish,
            Finish::Refused
        );
        assert_eq!(
            gemini.turn(&mut conv, &req).await.unwrap_err(),
            ProviderError::RateLimited {
                retry_after: Some(Duration::from_secs(7))
            }
        );
        assert!(matches!(
            gemini.turn(&mut conv, &req).await.unwrap_err(),
            ProviderError::Unavailable(m) if m.contains("overloaded")
        ));
        assert!(matches!(
            gemini.turn(&mut conv, &req).await.unwrap_err(),
            ProviderError::Rejected(m) if m.contains("API key not valid")
        ));
    }

    #[tokio::test]
    async fn unreachable_server_is_unavailable() {
        let gemini = client("http://127.0.0.1:9");
        let tools = tools();
        let mut conv = Conversation::new("q");
        assert!(matches!(
            gemini.turn(&mut conv, &request(&tools)).await.unwrap_err(),
            ProviderError::Unavailable(_)
        ));
    }

    #[test]
    fn optional_tool_uses_auto_mode() {
        let tools = tools();
        let mut req = request(&tools);
        req.require_tool = None;
        let body = request_body(&[], &req);
        assert_eq!(body["toolConfig"]["functionCallingConfig"]["mode"], "AUTO");
        let no_tools = request_body(&[], &TurnRequest { tools: &[], ..req });
        assert!(no_tools.get("tools").is_none());
    }
}
