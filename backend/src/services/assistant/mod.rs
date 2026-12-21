//! The AI SQL assistant (Phase 17): Explain and Fix.
//!
//! A request passes these gates before any text goes to a model provider:
//! the assistant is enabled on the server, the provider tier suits the user
//! (free tiers only for the demo account outside development), the per-user
//! rate limit, read access to the connection, the workspace switch, and the
//! workspace's monthly token budget (a shared daily allowance for demo
//! accounts). Every provider call is recorded in `assistant_usage` and the
//! audit log, without the prompt or the answer.

pub mod actions;
pub mod anthropic;
pub mod gemini;
pub mod provider;

use std::{sync::Arc, time::Duration};

use serde_json::json;
use uuid::Uuid;

use crate::{
    config::assistant::AssistantAction,
    database::assistant::{self as repo, UsageRow},
    errors::{AppError, AppResult},
    models::{
        assistant::{
            Answer, AssistantReply, AssistantUsage, ExplainRequest, FixRequest, TokenUsage,
            UpdateWorkspaceAssistant, WorkspaceAssistant,
        },
        schema::CatalogEntry,
        workspaces::{Access, Role},
    },
    services::{
        audit::{self, AuditEvent},
        auth::AuthUser,
        authz,
        schema::SchemaService,
    },
    state::AppState,
};

use provider::{Finish, Provider, ProviderError, ToolResult, Turn, TurnRequest, Usage};

/// The longest wait for a provider's advised retry delay.
const MAX_RETRY_WAIT: Duration = Duration::from_secs(10);

pub struct AssistantService<'a> {
    state: &'a AppState,
}

/// How a provider call ended, as recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Answered,
    Refused,
    Invalid,
    Failed,
}

impl Outcome {
    fn as_str(self) -> &'static str {
        match self {
            Outcome::Answered => "answered",
            Outcome::Refused => "refused",
            Outcome::Invalid => "invalid",
            Outcome::Failed => "failed",
        }
    }
}

/// The result of talking to the model, with what it cost.
struct ModelRun {
    result: Result<Answer, AppError>,
    outcome: Outcome,
    usage: Usage,
    model: String,
}

impl<'a> AssistantService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    /// Why `user` cannot use the assistant at all on this server, if so.
    fn server_gate(&self, user: &AuthUser) -> Result<Arc<Provider>, String> {
        let Some(provider) = self.state.assistant.clone() else {
            return Err("The AI assistant is not set up on this server.".into());
        };
        let config = &self.state.config;
        if !config.assistant.tier_allows(&config.environment, user.demo) {
            return Err("This server uses a free AI tier, whose data terms only suit the demo account. Ask the operator to set up a paid tier.".into());
        }
        Ok(provider)
    }

    pub async fn explain(
        &self,
        user: &AuthUser,
        req: &ExplainRequest,
    ) -> AppResult<AssistantReply> {
        let (provider, workspace_id) = self.admit(user, req.connection_id).await?;
        let catalog = self.catalog(user, req.connection_id).await?;
        let context = actions::schema_context(&catalog, &req.sql, false);
        let message = actions::explain_message(&req.sql, &context);
        let reply = self
            .run(
                user,
                &provider,
                AssistantAction::Explain,
                workspace_id,
                req.connection_id,
                message,
            )
            .await?;
        // Explain suggests no SQL; the flag describes the explained statement.
        let mut reply = reply;
        reply.answer.sql.clear();
        reply.answer.changes_data = reply.answer.changes_data || actions::changes_data(&req.sql);
        Ok(reply)
    }

    pub async fn fix(&self, user: &AuthUser, req: &FixRequest) -> AppResult<AssistantReply> {
        let (provider, workspace_id) = self.admit(user, req.connection_id).await?;
        let catalog = self.catalog(user, req.connection_id).await?;
        let context =
            actions::schema_context(&catalog, &req.sql, actions::lists_other_tables(&req.error));
        let message = actions::fix_message(&req.sql, &req.error, &context);
        let mut reply = self
            .run(
                user,
                &provider,
                AssistantAction::Fix,
                workspace_id,
                req.connection_id,
                message,
            )
            .await?;
        reply.answer.changes_data =
            reply.answer.changes_data || actions::changes_data(&reply.answer.sql);
        Ok(reply)
    }

    /// The gates before a provider call; returns the provider and the
    /// connection's workspace.
    async fn admit(
        &self,
        user: &AuthUser,
        connection_id: Uuid,
    ) -> AppResult<(Arc<Provider>, Uuid)> {
        let provider = self.server_gate(user).map_err(AppError::Forbidden)?;
        self.state
            .assistant_limiter
            .check(&user.user_id.to_string())
            .await?;
        let access =
            authz::connection(self.state, user.user_id, connection_id, Access::Read).await?;
        let workspace_id = access.record.workspace_id;
        // The demo account always has the assistant, under its daily allowance.
        if !user.demo {
            let (enabled, _) = repo::settings(&self.state.db, workspace_id)
                .await?
                .ok_or(AppError::NotFound("workspace"))?;
            if !enabled {
                return Err(AppError::Forbidden(
                    "A workspace admin has not turned the AI assistant on for this workspace."
                        .into(),
                ));
            }
        }
        self.check_quota(user, workspace_id).await?;
        Ok((provider, workspace_id))
    }

    async fn check_quota(&self, user: &AuthUser, workspace_id: Uuid) -> AppResult<()> {
        let config = &self.state.config.assistant;
        let db = &self.state.db;
        if user.demo {
            if repo::demo_requests_today(db).await? >= config.demo_daily_requests {
                return Err(AppError::QuotaExceeded(
                    "The demo's AI assistant allowance for today is used up. Try again tomorrow, or create a free account.".into(),
                ));
            }
        } else if config.monthly_tokens > 0 {
            let since = repo::month_start(db).await?;
            let (used, _) = repo::workspace_usage(db, workspace_id, since).await?;
            if used >= config.monthly_tokens {
                return Err(AppError::QuotaExceeded(
                    "This workspace has used its AI assistant allowance for the month.".into(),
                ));
            }
        }
        Ok(())
    }

    async fn catalog(&self, user: &AuthUser, connection_id: Uuid) -> AppResult<Vec<CatalogEntry>> {
        SchemaService::new(self.state)
            .catalog(user.user_id, connection_id)
            .await
    }

    /// Calls the model, then records usage and the audit event.
    async fn run(
        &self,
        user: &AuthUser,
        provider: &Provider,
        action: AssistantAction,
        workspace_id: Uuid,
        connection_id: Uuid,
        message: String,
    ) -> AppResult<AssistantReply> {
        let run = self.ask_model(provider, action, &message).await;
        let provider_id = provider.id().as_str();
        let row = UsageRow {
            workspace_id,
            user_id: user.user_id,
            demo: user.demo,
            action: action.as_str(),
            provider: provider_id,
            model: &run.model,
            input_tokens: run.usage.input,
            output_tokens: run.usage.output,
            cached_tokens: run.usage.cached,
            thinking_tokens: run.usage.thinking,
            outcome: run.outcome.as_str(),
        };
        if let Err(err) = repo::insert_usage(&self.state.db, &row).await {
            // Usage feeds the quota; losing a row must not lose the answer.
            tracing::error!(error = %err, "could not record assistant usage");
        }
        audit::record(
            &self.state.db,
            AuditEvent::new(Some(user.user_id), "assistant.requested")
                .workspace(Some(workspace_id))
                .connection(connection_id)
                .detail(json!({
                    "action": action.as_str(),
                    "provider": provider_id,
                    "model": run.model,
                    "input_tokens": run.usage.input,
                    "output_tokens": run.usage.output,
                    "outcome": run.outcome.as_str(),
                })),
        )
        .await;
        let answer = run.result?;
        Ok(AssistantReply {
            action: action.as_str(),
            answer,
            provider: provider_id,
            model: run.model,
            usage: TokenUsage {
                input_tokens: run.usage.input,
                output_tokens: run.usage.output,
            },
        })
    }

    /// One answer through `submit_answer`. An answer that is missing or
    /// malformed is sent back once with the problem; then it is given up.
    async fn ask_model(
        &self,
        provider: &Provider,
        action: AssistantAction,
        message: &str,
    ) -> ModelRun {
        let config = &self.state.config.assistant;
        let settings = config.action(action);
        let tools = [actions::submit_answer_tool()];
        let system = actions::system_prompt(action);
        let request = TurnRequest {
            system: &system,
            tools: &tools,
            model: &settings.model,
            effort: settings.effort,
            max_output_tokens: config.max_output_tokens,
            require_tool: Some(actions::SUBMIT_ANSWER),
        };
        let mut conversation = provider.start(message);
        let mut run = ModelRun {
            result: Err(incomplete()),
            outcome: Outcome::Invalid,
            usage: Usage::default(),
            model: settings.model.clone(),
        };
        for attempt in 0..2 {
            let turn = match turn_with_retry(provider, &mut conversation, &request).await {
                Ok(turn) => turn,
                Err(err) => {
                    run.result = Err(provider_failure(&err));
                    run.outcome = Outcome::Failed;
                    return run;
                }
            };
            run.usage.add(turn.usage);
            run.model = turn.model.clone();
            if turn.finish == Finish::Refused {
                run.result = Err(AppError::BadRequest(
                    "The assistant declined to answer this request. Try rephrasing it or changing the SQL.".into(),
                ));
                run.outcome = Outcome::Refused;
                return run;
            }
            match read_answer(&turn) {
                Ok(answer) => {
                    run.result = Ok(answer);
                    run.outcome = Outcome::Answered;
                    return run;
                }
                Err(problem) if attempt == 0 && turn.finish != Finish::MaxTokens => {
                    correct(provider, &mut conversation, &turn, problem);
                }
                Err(_) => break,
            }
        }
        run
    }

    /// A workspace's assistant settings and whether the member can use it.
    pub async fn workspace_settings(
        &self,
        user: &AuthUser,
        workspace_id: Uuid,
    ) -> AppResult<WorkspaceAssistant> {
        let (role, _) = authz::workspace_role(self.state, user.user_id, workspace_id).await?;
        let (enabled, sample_values) = repo::settings(&self.state.db, workspace_id)
            .await?
            .ok_or(AppError::NotFound("workspace"))?;
        Ok(self.describe(user, role, enabled, sample_values))
    }

    pub async fn update_workspace(
        &self,
        user: &AuthUser,
        workspace_id: Uuid,
        req: &UpdateWorkspaceAssistant,
    ) -> AppResult<WorkspaceAssistant> {
        let (role, _) =
            authz::require_role(self.state, user.user_id, workspace_id, Role::Admin).await?;
        let config = &self.state.config.assistant;
        if req.enabled == Some(true) {
            self.server_gate(user).map_err(AppError::BadRequest)?;
        }
        if req.sample_values == Some(true) && !config.sample_values_allowed {
            return Err(AppError::validation(
                "sample_values",
                "this server does not allow sending sample values to the assistant",
            ));
        }
        let (enabled, sample_values) =
            repo::update_settings(&self.state.db, workspace_id, req.enabled, req.sample_values)
                .await?;
        audit::record(
            &self.state.db,
            AuditEvent::new(Some(user.user_id), "workspace.assistant_updated")
                .workspace(Some(workspace_id))
                .target("workspace", workspace_id)
                .detail(json!({
                    "enabled": enabled,
                    "sample_values": sample_values,
                    "provider": config.provider.as_str(),
                    "tier": config.tier.as_str(),
                })),
        )
        .await;
        Ok(self.describe(user, role, enabled, sample_values))
    }

    fn describe(
        &self,
        user: &AuthUser,
        role: Role,
        enabled: bool,
        sample_values: bool,
    ) -> WorkspaceAssistant {
        let config = &self.state.config.assistant;
        let unavailable_reason = match self.server_gate(user) {
            Err(reason) => Some(reason),
            Ok(_) if !user.demo && !enabled => {
                Some("A workspace admin has not turned the AI assistant on.".into())
            }
            Ok(_) => None,
        };
        WorkspaceAssistant {
            available: unavailable_reason.is_none(),
            unavailable_reason,
            enabled,
            sample_values,
            sample_values_allowed: config.sample_values_allowed,
            can_manage: role >= Role::Admin && !user.demo,
            provider: config.provider.as_str(),
            tier: config.tier.as_str(),
            model: config.action(AssistantAction::Explain).model.clone(),
            data_notice: config.data_notice(),
        }
    }

    /// The workspace's assistant usage this month.
    pub async fn usage(
        &self,
        user: &AuthUser,
        workspace_id: Option<Uuid>,
    ) -> AppResult<AssistantUsage> {
        let workspace_id = authz::resolve_workspace(self.state, user.user_id, workspace_id).await?;
        let db = &self.state.db;
        let month_start = repo::month_start(db).await?;
        let (tokens_used, requests) = repo::workspace_usage(db, workspace_id, month_start).await?;
        let budget = self.state.config.assistant.monthly_tokens.max(0);
        let percent_used = if budget > 0 {
            (tokens_used as f64 / budget as f64 * 100.0).min(100.0)
        } else {
            0.0
        };
        Ok(AssistantUsage {
            workspace_id,
            month_start,
            tokens_used,
            requests,
            monthly_budget: budget,
            percent_used: (percent_used * 10.0).round() / 10.0,
            warning: budget > 0 && percent_used >= 80.0,
        })
    }
}

/// One turn; a transient failure is retried once, after the provider's
/// advised delay when it is short.
async fn turn_with_retry(
    provider: &Provider,
    conversation: &mut provider::Conversation,
    request: &TurnRequest<'_>,
) -> Result<Turn, ProviderError> {
    match provider.turn(conversation, request).await {
        Err(err) if err.is_transient() => {
            let wait = match &err {
                ProviderError::RateLimited {
                    retry_after: Some(delay),
                } => *delay,
                _ => Duration::from_secs(1),
            };
            if wait > MAX_RETRY_WAIT {
                return Err(err);
            }
            tokio::time::sleep(wait).await;
            provider.turn(conversation, request).await
        }
        other => other,
    }
}

/// The checked answer from a turn's `submit_answer` call.
fn read_answer(turn: &Turn) -> Result<Answer, String> {
    let call = turn
        .calls
        .iter()
        .find(|c| c.name == actions::SUBMIT_ANSWER)
        .ok_or_else(|| {
            format!(
                "Answer by calling the `{}` tool with every field.",
                actions::SUBMIT_ANSWER
            )
        })?;
    let answer: Answer = serde_json::from_value(call.args.clone()).map_err(|e| {
        format!("The `submit_answer` arguments are invalid: {e}. Call it again with every field.")
    })?;
    answer.check()?;
    Ok(answer)
}

/// Tells the model what was wrong with its last turn.
fn correct(
    provider: &Provider,
    conversation: &mut provider::Conversation,
    turn: &Turn,
    problem: String,
) {
    if turn.calls.is_empty() {
        provider.add_user_text(conversation, &problem);
        return;
    }
    let results = turn
        .calls
        .iter()
        .map(|call| ToolResult {
            call_id: call.id.clone(),
            name: call.name.clone(),
            content: json!(if call.name == actions::SUBMIT_ANSWER {
                problem.clone()
            } else {
                format!(
                    "Unknown tool `{}`. Only `submit_answer` is available.",
                    call.name
                )
            }),
            is_error: true,
        })
        .collect();
    provider.add_tool_results(conversation, results);
}

fn incomplete() -> AppError {
    AppError::AssistantUnavailable("The assistant's answer was incomplete. Try again.".into())
}

/// What users see when the provider fails; the details go to the logs.
fn provider_failure(err: &ProviderError) -> AppError {
    match err {
        ProviderError::RateLimited { .. } => {
            tracing::warn!(error = %err, "assistant provider rate limited");
            AppError::AssistantUnavailable(
                "The AI assistant is busy. Try again in a minute.".into(),
            )
        }
        ProviderError::Unavailable(_) => {
            tracing::warn!(error = %err, "assistant provider unavailable");
            AppError::AssistantUnavailable(
                "The AI assistant is not responding right now. Try again in a minute.".into(),
            )
        }
        ProviderError::Rejected(_) => {
            tracing::error!(error = %err, "assistant provider rejected the request");
            AppError::AssistantUnavailable(
                "The AI assistant is not available because of a configuration problem on the server.".into(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use provider::ToolCall;

    fn turn(calls: Vec<ToolCall>) -> Turn {
        Turn {
            text: String::new(),
            calls,
            finish: Finish::ToolCalls,
            usage: Usage::default(),
            model: "m".into(),
        }
    }

    #[test]
    fn reads_a_valid_answer() {
        let t = turn(vec![ToolCall {
            id: "1".into(),
            name: "submit_answer".into(),
            args: json!({ "sql": "", "explanation": "Counts rows.", "assumptions": [],
                          "warnings": [], "changes_data": false }),
        }]);
        assert_eq!(read_answer(&t).unwrap().explanation, "Counts rows.");
    }

    #[test]
    fn explains_what_is_wrong_with_an_answer() {
        assert!(read_answer(&turn(vec![]))
            .unwrap_err()
            .contains("submit_answer"));
        let missing = turn(vec![ToolCall {
            id: "1".into(),
            name: "submit_answer".into(),
            args: json!({ "sql": "select 1" }),
        }]);
        assert!(read_answer(&missing).unwrap_err().contains("invalid"));
        let empty = turn(vec![ToolCall {
            id: "1".into(),
            name: "submit_answer".into(),
            args: json!({ "sql": "", "explanation": " ", "assumptions": [],
                          "warnings": [], "changes_data": false }),
        }]);
        assert!(read_answer(&empty).unwrap_err().contains("explanation"));
    }

    #[test]
    fn provider_failures_hide_details() {
        let err = provider_failure(&ProviderError::Rejected("HTTP 401: key AIza...".into()));
        assert!(!err.to_string().contains("AIza"));
        assert_eq!(err.code(), "assistant_unavailable");
    }
}
