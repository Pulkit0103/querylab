//! The provider-neutral model interface.
//!
//! Actions, limits and the UI are written once against [`Provider`]; each
//! adapter ([`super::gemini`], [`super::anthropic`]) maps these types to its
//! API. A [`Conversation`] keeps the provider's own message format, so model
//! replies (including signatures and thinking blocks the next request needs)
//! are sent back unchanged.

use std::time::Duration;

use serde_json::Value;

use crate::config::{
    assistant::{AssistantConfig, AssistantProvider, Effort},
    ConfigError,
};

use super::{anthropic, gemini};

/// A tool the model may call.
#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON Schema of the arguments: an object with `additionalProperties:
    /// false` and every property required (strict tool use).
    pub schema: Value,
}

/// Settings for one model turn.
#[derive(Debug, Clone)]
pub struct TurnRequest<'a> {
    pub system: &'a str,
    pub tools: &'a [ToolSpec],
    pub model: &'a str,
    pub effort: Effort,
    pub max_output_tokens: u32,
    /// The model must answer by calling this tool (where the provider can
    /// enforce it; otherwise the system prompt asks for it).
    pub require_tool: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub args: Value,
}

/// The answer to one tool call.
#[derive(Debug, Clone)]
pub struct ToolResult {
    pub call_id: String,
    pub name: String,
    pub content: Value,
    pub is_error: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    /// The model finished its reply.
    Done,
    /// The model called tools and waits for their results.
    ToolCalls,
    /// The reply was cut off at the output-token limit.
    MaxTokens,
    /// The model or the provider's safety system declined.
    Refused,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    /// All input tokens, cached ones included.
    pub input: i64,
    /// Output tokens, thinking included.
    pub output: i64,
    /// Input tokens read from a cache.
    pub cached: i64,
    /// Output tokens spent thinking, where the provider reports them.
    pub thinking: i64,
}

impl Usage {
    pub fn add(&mut self, other: Usage) {
        self.input += other.input;
        self.output += other.output;
        self.cached += other.cached;
        self.thinking += other.thinking;
    }

    pub fn total(&self) -> i64 {
        self.input + self.output
    }
}

/// One model reply, in neutral form.
#[derive(Debug, Clone)]
pub struct Turn {
    pub text: String,
    pub calls: Vec<ToolCall>,
    pub finish: Finish,
    pub usage: Usage,
    /// The model that answered (a fallback model, when one took over).
    pub model: String,
}

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum ProviderError {
    /// The provider's rate limit or quota (HTTP 429).
    #[error("the model provider is rate limiting requests")]
    RateLimited { retry_after: Option<Duration> },
    /// Overloaded, a server error, a timeout or a network failure.
    #[error("the model provider is unavailable: {0}")]
    Unavailable(String),
    /// The provider refused the request itself (bad key, bad model, bad
    /// request). An operator has to fix the configuration.
    #[error("the model provider rejected the request: {0}")]
    Rejected(String),
}

impl ProviderError {
    /// Worth one more attempt.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            ProviderError::RateLimited { .. } | ProviderError::Unavailable(_)
        )
    }
}

/// A conversation in the provider's own message format.
#[derive(Debug, Clone)]
pub enum Conversation {
    Gemini(gemini::Conversation),
    Anthropic(anthropic::Conversation),
}

/// The configured model provider.
#[derive(Clone)]
pub enum Provider {
    Gemini(gemini::GeminiClient),
    Anthropic(anthropic::AnthropicClient),
}

impl std::fmt::Debug for Provider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.id().as_str())
    }
}

impl Provider {
    /// The provider for `config`, or `None` when the assistant is off.
    pub fn from_config(config: &AssistantConfig) -> Result<Option<Self>, ConfigError> {
        if !config.enabled {
            return Ok(None);
        }
        Ok(Some(match config.provider {
            AssistantProvider::Gemini => Provider::Gemini(gemini::GeminiClient::new(config)?),
            AssistantProvider::Anthropic => {
                Provider::Anthropic(anthropic::AnthropicClient::new(config)?)
            }
        }))
    }

    pub fn id(&self) -> AssistantProvider {
        match self {
            Provider::Gemini(_) => AssistantProvider::Gemini,
            Provider::Anthropic(_) => AssistantProvider::Anthropic,
        }
    }

    /// Starts a conversation with the user's first message.
    pub fn start(&self, user_text: &str) -> Conversation {
        match self {
            Provider::Gemini(_) => Conversation::Gemini(gemini::Conversation::new(user_text)),
            Provider::Anthropic(_) => {
                Conversation::Anthropic(anthropic::Conversation::new(user_text))
            }
        }
    }

    /// Runs one model turn and appends the reply to `conversation`.
    pub async fn turn(
        &self,
        conversation: &mut Conversation,
        request: &TurnRequest<'_>,
    ) -> Result<Turn, ProviderError> {
        match (self, conversation) {
            (Provider::Gemini(client), Conversation::Gemini(c)) => client.turn(c, request).await,
            (Provider::Anthropic(client), Conversation::Anthropic(c)) => {
                client.turn(c, request).await
            }
            _ => Err(ProviderError::Rejected(
                "conversation started with another provider".into(),
            )),
        }
    }

    /// Adds a user message (a correction after a turn without tool calls).
    pub fn add_user_text(&self, conversation: &mut Conversation, text: &str) {
        match conversation {
            Conversation::Gemini(c) => c.add_user_text(text),
            Conversation::Anthropic(c) => c.add_user_text(text),
        }
    }

    /// Answers the tool calls of the last turn.
    pub fn add_tool_results(&self, conversation: &mut Conversation, results: Vec<ToolResult>) {
        match conversation {
            Conversation::Gemini(c) => c.add_tool_results(results),
            Conversation::Anthropic(c) => c.add_tool_results(results),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_adds_up() {
        let mut u = Usage {
            input: 10,
            output: 5,
            cached: 2,
            thinking: 1,
        };
        u.add(Usage {
            input: 1,
            output: 1,
            cached: 0,
            thinking: 0,
        });
        assert_eq!(u.total(), 17);
        assert_eq!(u.cached, 2);
    }

    #[test]
    fn disabled_config_has_no_provider() {
        assert!(Provider::from_config(&AssistantConfig::disabled())
            .unwrap()
            .is_none());
    }

    #[test]
    fn transient_errors() {
        assert!(ProviderError::RateLimited { retry_after: None }.is_transient());
        assert!(ProviderError::Unavailable("x".into()).is_transient());
        assert!(!ProviderError::Rejected("x".into()).is_transient());
    }
}
