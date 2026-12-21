//! Anthropic adapter, through the official `anthropic` crate.
//!
//! * Requests go to the beta Messages endpoint so server-side fallbacks can
//!   be turned on (`fallbacks: "default"`): if the model declines, the API
//!   retries on a fallback model it picks.
//! * Forced `tool_choice` is not accepted by current models, so a required
//!   tool uses `auto` with a strict tool and the system prompt asks for it.
//! * Effort is set explicitly (`output_config.effort`); thinking is left to
//!   the model's default.
//! * The model's reply goes back unchanged (thinking blocks included), minus
//!   empty text blocks, which the API rejects.

use anthropic::{
    types::beta::{
        messages::{
            BetaContentBlock, BetaEffortLevel, BetaFallbacksParam, BetaMessage, BetaMessageParam,
            BetaOutputConfig, BetaStopReason, BetaTool, BetaToolChoice, BetaToolInputSchema,
            BetaToolUseBlock, MessageCreateParams,
        },
        AnthropicBeta,
    },
    CallError, Client,
};
use serde_json::Value;

use crate::config::{
    assistant::{AssistantConfig, Effort},
    ConfigError,
};

use super::provider::{Finish, ProviderError, ToolCall, ToolResult, Turn, TurnRequest, Usage};

const MAX_ERROR_CHARS: usize = 300;

#[derive(Clone)]
pub struct AnthropicClient {
    client: Client,
    fallbacks: bool,
}

impl AnthropicClient {
    pub fn new(config: &AssistantConfig) -> Result<Self, ConfigError> {
        let key = config
            .anthropic_api_key
            .as_ref()
            .ok_or(ConfigError::Missing("ANTHROPIC_API_KEY"))?;
        let mut builder = Client::builder()
            .api_key(key.expose())
            // The assistant service retries once itself.
            .max_retries(0)
            .timeout(config.timeout);
        if let Some(url) = &config.anthropic_base_url {
            builder = builder.base_url(url.clone());
        }
        let client = builder.build().map_err(|e| ConfigError::Invalid {
            name: "ANTHROPIC_API_KEY",
            reason: e.to_string(),
        })?;
        Ok(Self::from_client(client, config.anthropic_fallbacks))
    }

    /// Wraps an existing client (tests use one with a mock transport).
    pub fn from_client(client: Client, fallbacks: bool) -> Self {
        Self { client, fallbacks }
    }

    fn params(
        &self,
        conversation: &Conversation,
        request: &TurnRequest<'_>,
    ) -> MessageCreateParams {
        let mut params = MessageCreateParams::new(
            request.model.to_string(),
            conversation.messages.clone(),
            i64::from(request.max_output_tokens),
        )
        .system(request.system.to_string())
        .output_config(BetaOutputConfig::new().effort(effort(request.effort)));
        if !request.tools.is_empty() {
            for tool in request.tools {
                params = params.add_tool(
                    BetaTool::new(
                        tool.name,
                        BetaToolInputSchema::from_raw(tool.schema.clone()),
                    )
                    .description(tool.description.to_string())
                    .strict(true),
                );
            }
            params = params.tool_choice(BetaToolChoice::auto());
        }
        if self.fallbacks {
            params = params
                .add_beta(AnthropicBeta::ServerSideFallback2026_07_01)
                .fallbacks(BetaFallbacksParam::Default);
        }
        params
    }

    pub async fn turn(
        &self,
        conversation: &mut Conversation,
        request: &TurnRequest<'_>,
    ) -> Result<Turn, ProviderError> {
        let params = self.params(conversation, request);
        let mut reply = self
            .client
            .beta()
            .messages()
            .create(&params)
            .await
            .map_err(map_error)?;
        let turn = to_turn(&reply);
        conversation.pending = reply.tool_uses().cloned().collect();
        prepare_for_replay(&mut reply);
        if !reply.content.is_empty() {
            conversation.messages.push(reply.into());
        }
        Ok(turn)
    }
}

/// The conversation as Messages API messages.
#[derive(Debug, Clone)]
pub struct Conversation {
    messages: Vec<BetaMessageParam>,
    /// The tool calls of the last reply, answered by `add_tool_results`.
    pending: Vec<BetaToolUseBlock>,
}

impl Conversation {
    pub fn new(user_text: &str) -> Self {
        Self {
            messages: vec![BetaMessageParam::user(user_text.to_string())],
            pending: Vec::new(),
        }
    }

    pub fn add_user_text(&mut self, text: &str) {
        self.messages.push(BetaMessageParam::user(text.to_string()));
    }

    pub fn add_tool_results(&mut self, results: Vec<ToolResult>) {
        let blocks: Vec<_> = self
            .pending
            .iter()
            .map(|call| match results.iter().find(|r| r.call_id == call.id) {
                Some(r) if r.is_error => call.error_result(content_text(&r.content)),
                Some(r) => call.result(content_text(&r.content)),
                // Every call needs a result in the next message.
                None => call.error_result("This tool call was not run.".to_string()),
            })
            .collect();
        if !blocks.is_empty() {
            self.messages.push(BetaMessageParam::user(blocks));
        }
        self.pending.clear();
    }
}

fn content_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn effort(effort: Effort) -> BetaEffortLevel {
    match effort {
        Effort::Low => BetaEffortLevel::Low,
        Effort::Medium => BetaEffortLevel::Medium,
        Effort::High => BetaEffortLevel::High,
    }
}

fn to_turn(reply: &BetaMessage) -> Turn {
    let calls: Vec<ToolCall> = reply
        .tool_uses()
        .map(|c| ToolCall {
            id: c.id.clone(),
            name: c.name.clone(),
            args: c.input.clone(),
        })
        .collect();
    let finish = match &reply.stop_reason {
        Some(BetaStopReason::ToolUse) => Finish::ToolCalls,
        Some(BetaStopReason::MaxTokens) => Finish::MaxTokens,
        Some(BetaStopReason::Refusal) => Finish::Refused,
        _ if !calls.is_empty() => Finish::ToolCalls,
        _ => Finish::Done,
    };
    let u = &reply.usage;
    let cache_read = u.cache_read_input_tokens.unwrap_or(0);
    let cache_write = u.cache_creation_input_tokens.unwrap_or(0);
    Turn {
        text: reply.text(),
        calls,
        finish,
        usage: Usage {
            input: u.input_tokens + cache_read + cache_write,
            output: u.output_tokens,
            cached: cache_read,
            thinking: 0,
        },
        model: reply.model.to_string(),
    }
}

/// Drops what the API must not receive again: blocks produced before a
/// fallback took over (thinking from another model, its tool calls), and
/// empty text blocks.
fn prepare_for_replay(reply: &mut BetaMessage) {
    if let Some(last_fallback) = reply.content.iter().rposition(|b| b.kind() == "fallback") {
        let mut index = 0;
        reply.content.retain(|block| {
            let keep = index >= last_fallback
                || !matches!(
                    block,
                    BetaContentBlock::Thinking(_)
                        | BetaContentBlock::RedactedThinking(_)
                        | BetaContentBlock::ToolUse(_)
                );
            index += 1;
            keep
        });
    }
    reply.content.retain(|block| match block {
        BetaContentBlock::Text(text) => !text.text.is_empty(),
        _ => true,
    });
}

fn map_error(error: CallError) -> ProviderError {
    match error {
        CallError::Api(e) => {
            let status = e.status().as_u16();
            let message: String = e
                .message()
                .unwrap_or("no details")
                .chars()
                .take(MAX_ERROR_CHARS)
                .collect();
            match status {
                429 => ProviderError::RateLimited {
                    retry_after: e.retry_after(),
                },
                500..=599 => ProviderError::Unavailable(format!("HTTP {status}: {message}")),
                _ => ProviderError::Rejected(format!("HTTP {status}: {message}")),
            }
        }
        CallError::Timeout(_) => ProviderError::Unavailable("request timed out".into()),
        CallError::Connection(_) => {
            ProviderError::Unavailable("could not reach the Anthropic API".into())
        }
        other => ProviderError::Unavailable(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use anthropic::transport::mock::{InstantSleep, MockHttpClient};
    use serde_json::json;

    use super::*;
    use crate::services::assistant::provider::ToolSpec;

    fn client(mock: &MockHttpClient, fallbacks: bool) -> AnthropicClient {
        let client = Client::builder()
            .api_key("test-key")
            .max_retries(0)
            .http_client(mock.clone())
            .async_sleep(InstantSleep::new())
            .build()
            .unwrap();
        AnthropicClient::from_client(client, fallbacks)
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
            model: "claude-opus-5-5",
            effort: Effort::Medium,
            max_output_tokens: 1024,
            require_tool: Some("submit_answer"),
        }
    }

    fn message(content: Value, stop_reason: &str) -> Value {
        json!({
            "id": "msg_1",
            "type": "message",
            "role": "assistant",
            "model": "claude-opus-5-5",
            "content": content,
            "stop_reason": stop_reason,
            "stop_sequence": null,
            "usage": {
                "input_tokens": 50,
                "output_tokens": 20,
                "cache_read_input_tokens": 100,
                "cache_creation_input_tokens": 10
            }
        })
    }

    #[tokio::test]
    async fn sends_a_strict_tool_and_maps_the_call() {
        let mock = MockHttpClient::new();
        mock.push_json(
            200,
            message(
                json!([
                    { "type": "thinking", "thinking": "", "signature": "sig" },
                    { "type": "text", "text": "" },
                    { "type": "tool_use", "id": "toolu_1", "name": "submit_answer",
                      "input": { "sql": "select 1" } }
                ]),
                "tool_use",
            ),
        );
        let anthropic = client(&mock, true);
        let tools = tools();
        let mut conv = Conversation::new("Explain select 1");
        let turn = anthropic.turn(&mut conv, &request(&tools)).await.unwrap();

        assert_eq!(turn.finish, Finish::ToolCalls);
        assert_eq!(
            turn.calls,
            vec![ToolCall {
                id: "toolu_1".into(),
                name: "submit_answer".into(),
                args: json!({ "sql": "select 1" })
            }]
        );
        assert_eq!(
            turn.usage,
            Usage {
                input: 160,
                output: 20,
                cached: 100,
                thinking: 0
            }
        );
        assert_eq!(turn.model, "claude-opus-5-5");

        let sent = mock.last_request();
        assert_eq!(sent.uri.path(), "/v1/messages");
        assert!(sent
            .header("anthropic-beta")
            .unwrap_or_default()
            .contains("server-side-fallback-2026-07-01"));
        let body = sent.json();
        assert_eq!(body["model"], "claude-opus-5-5");
        assert_eq!(body["system"], "You explain SQL.");
        assert_eq!(body["fallbacks"], "default");
        assert_eq!(body["output_config"]["effort"], "medium");
        assert_eq!(body["tool_choice"]["type"], "auto");
        assert_eq!(body["tools"][0]["name"], "submit_answer");
        assert_eq!(body["tools"][0]["strict"], true);
        assert!(body.get("thinking").is_none());
    }

    #[tokio::test]
    async fn tool_results_follow_the_unchanged_reply() {
        let mock = MockHttpClient::new();
        mock.push_json(
            200,
            message(
                json!([
                    { "type": "thinking", "thinking": "", "signature": "sig" },
                    { "type": "tool_use", "id": "toolu_1", "name": "submit_answer", "input": {} }
                ]),
                "tool_use",
            ),
        )
        .push_json(
            200,
            message(json!([{ "type": "text", "text": "Done." }]), "end_turn"),
        );
        let anthropic = client(&mock, false);
        let tools = tools();
        let mut conv = Conversation::new("q");
        anthropic.turn(&mut conv, &request(&tools)).await.unwrap();
        conv.add_tool_results(vec![ToolResult {
            call_id: "toolu_1".into(),
            name: "submit_answer".into(),
            content: json!("sql is required"),
            is_error: true,
        }]);
        let turn = anthropic.turn(&mut conv, &request(&tools)).await.unwrap();
        assert_eq!((turn.finish, turn.text.as_str()), (Finish::Done, "Done."));

        let body = mock.last_request().json();
        assert!(mock.last_request().header("anthropic-beta").is_none());
        assert!(body.get("fallbacks").is_none());
        let messages = body["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[1]["role"], "assistant");
        assert_eq!(messages[1]["content"][0]["type"], "thinking");
        assert_eq!(messages[1]["content"][0]["signature"], "sig");
        let result = &messages[2]["content"][0];
        assert_eq!(result["type"], "tool_result");
        assert_eq!(result["tool_use_id"], "toolu_1");
        assert_eq!(result["is_error"], true);
    }

    #[tokio::test]
    async fn maps_refusals_limits_and_errors() {
        let mock = MockHttpClient::new();
        mock.push_json(200, message(json!([]), "refusal"))
            .push_json(
                200,
                message(json!([{ "type": "text", "text": "par" }]), "max_tokens"),
            )
            .push_response(
                axum::http::Response::builder()
                    .status(429)
                    .header("content-type", "application/json")
                    .header("retry-after", "3")
                    .body(
                        r#"{"type":"error","error":{"type":"rate_limit_error","message":"slow down"}}"#,
                    )
                    .unwrap(),
            )
            .push_json(
                529,
                r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
            )
            .push_json(
                401,
                r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#,
            );
        let anthropic = client(&mock, true);
        let tools = tools();
        let req = request(&tools);
        let mut conv = Conversation::new("q");
        assert_eq!(
            anthropic.turn(&mut conv, &req).await.unwrap().finish,
            Finish::Refused
        );
        assert_eq!(
            anthropic.turn(&mut conv, &req).await.unwrap().finish,
            Finish::MaxTokens
        );
        assert_eq!(
            anthropic.turn(&mut conv, &req).await.unwrap_err(),
            ProviderError::RateLimited {
                retry_after: Some(std::time::Duration::from_secs(3))
            }
        );
        assert!(matches!(
            anthropic.turn(&mut conv, &req).await.unwrap_err(),
            ProviderError::Unavailable(_)
        ));
        assert!(matches!(
            anthropic.turn(&mut conv, &req).await.unwrap_err(),
            ProviderError::Rejected(m) if m.contains("invalid x-api-key")
        ));
    }

    #[test]
    fn blocks_before_a_fallback_are_not_replayed() {
        let mut reply: BetaMessage = serde_json::from_value(message(
            json!([
                { "type": "thinking", "thinking": "", "signature": "a" },
                { "type": "tool_use", "id": "t0", "name": "submit_answer", "input": {} },
                { "type": "fallback", "from": { "model": "claude-opus-5-5" },
                  "to": { "model": "claude-opus-5" },
                  "trigger": { "type": "refusal", "category": null } },
                { "type": "text", "text": "" },
                { "type": "tool_use", "id": "t1", "name": "submit_answer", "input": {} }
            ]),
            "tool_use",
        ))
        .unwrap();
        prepare_for_replay(&mut reply);
        let kinds: Vec<&str> = reply.content.iter().map(|b| b.kind()).collect();
        assert_eq!(kinds, ["fallback", "tool_use"]);
    }
}
