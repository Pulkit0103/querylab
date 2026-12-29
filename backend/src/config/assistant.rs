//! Settings for the AI SQL assistant (Phase 17).
//!
//! The assistant talks to Google Gemini or the Anthropic API, chosen per
//! deployment. The Helm chart renders `values.yaml` into these environment
//! variables; Render and local development set them directly.

use std::{fmt, time::Duration};

use super::{optional, parse_or, ConfigError, Environment};

pub const DEFAULT_GEMINI_MODEL: &str = "gemini-3.8-flash";
pub const DEFAULT_ANTHROPIC_MODEL: &str = "claude-opus-5-5";
pub const DEFAULT_GEMINI_BASE_URL: &str = "https://generativelanguage.googleapis.com";
/// Answers when the main Gemini model is overloaded or slow; a lighter model
/// keeps capacity when the larger ones run out (common on the free tier).
pub const DEFAULT_GEMINI_FALLBACK_MODEL: &str = "gemini-3.5-flash-lite";

/// A secret that never appears in `Debug` output or logs.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssistantProvider {
    Gemini,
    Anthropic,
}

impl AssistantProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            AssistantProvider::Gemini => "gemini",
            AssistantProvider::Anthropic => "anthropic",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            AssistantProvider::Gemini => DEFAULT_GEMINI_MODEL,
            AssistantProvider::Anthropic => DEFAULT_ANTHROPIC_MODEL,
        }
    }

    /// The Anthropic API has no default: moving to another model is an
    /// operator's choice there.
    fn default_fallback_model(self) -> Option<&'static str> {
        match self {
            AssistantProvider::Gemini => Some(DEFAULT_GEMINI_FALLBACK_MODEL),
            AssistantProvider::Anthropic => None,
        }
    }
}

/// Whether prompts go to a provider's free or paid service. Free-tier
/// prompts may be used to improve the provider's products, so free is only
/// allowed for the demo account and outside production (see [`AssistantConfig::allows`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssistantTier {
    Free,
    Paid,
}

impl AssistantTier {
    pub fn as_str(self) -> &'static str {
        match self {
            AssistantTier::Free => "free",
            AssistantTier::Paid => "paid",
        }
    }
}

/// What the assistant is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssistantAction {
    Explain,
    Fix,
    Ask,
    Optimize,
}

impl AssistantAction {
    pub const ALL: [AssistantAction; 4] = [
        AssistantAction::Explain,
        AssistantAction::Fix,
        AssistantAction::Ask,
        AssistantAction::Optimize,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            AssistantAction::Explain => "explain",
            AssistantAction::Fix => "fix",
            AssistantAction::Ask => "ask",
            AssistantAction::Optimize => "optimize",
        }
    }

    fn env_suffix(self) -> &'static str {
        match self {
            AssistantAction::Explain => "EXPLAIN",
            AssistantAction::Fix => "FIX",
            AssistantAction::Ask => "ASK",
            AssistantAction::Optimize => "OPTIMIZE",
        }
    }

    fn default_effort(self) -> Effort {
        match self {
            AssistantAction::Explain => Effort::Low,
            AssistantAction::Fix | AssistantAction::Ask => Effort::Medium,
            AssistantAction::Optimize => Effort::High,
        }
    }
}

/// How hard the model should think. Gemini maps it to `thinkingLevel`, the
/// Anthropic API to `output_config.effort`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effort {
    Low,
    Medium,
    High,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
        }
    }

    fn parse(name: &'static str, raw: &str) -> Result<Self, ConfigError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" => Ok(Effort::Low),
            "medium" => Ok(Effort::Medium),
            "high" => Ok(Effort::High),
            other => Err(ConfigError::Invalid {
                name,
                reason: format!("unknown effort `{other}` (use low, medium or high)"),
            }),
        }
    }
}

/// The model and effort used for one action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionSettings {
    pub model: String,
    pub effort: Effort,
}

#[derive(Clone, Debug)]
pub struct AssistantConfig {
    /// Off unless explicitly enabled; also off without a provider key.
    pub enabled: bool,
    pub provider: AssistantProvider,
    pub tier: AssistantTier,
    /// Lets customer workspaces use a free tier anyway (logged at start-up).
    pub allow_free_tier_for_customers: bool,
    /// Explain, Fix, Ask, Optimize, in [`AssistantAction::ALL`] order.
    actions: [ActionSettings; 4],
    /// Ceiling for the workspace switch that allows sample values.
    pub sample_values_allowed: bool,
    pub rate_limit_per_minute: u32,
    /// Input plus output tokens per workspace per calendar month (UTC).
    pub monthly_tokens: i64,
    /// Requests per UTC day, shared by every demo account.
    pub demo_daily_requests: i64,
    /// Upper bound for one assistant request, every provider call included.
    /// Kept below the API's request timeout (see `Config::from_env`).
    pub timeout: Duration,
    /// Model to answer with when the action's model is overloaded, rate
    /// limited or too slow. `None` retries the same model.
    pub fallback_model: Option<String>,
    pub max_output_tokens: u32,
    pub gemini_base_url: String,
    pub gemini_api_version: String,
    pub gemini_api_key: Option<Secret>,
    /// Empty means the SDK's default (the Anthropic API).
    pub anthropic_base_url: Option<String>,
    pub anthropic_api_key: Option<Secret>,
    /// Server-side fallbacks when the model declines a request.
    pub anthropic_fallbacks: bool,
}

impl AssistantConfig {
    /// Everything off: the default for tests and deployments without keys.
    pub fn disabled() -> Self {
        let provider = AssistantProvider::Gemini;
        Self {
            enabled: false,
            provider,
            tier: AssistantTier::Free,
            allow_free_tier_for_customers: false,
            actions: AssistantAction::ALL.map(|a| ActionSettings {
                model: provider.default_model().into(),
                effort: a.default_effort(),
            }),
            sample_values_allowed: false,
            rate_limit_per_minute: 10,
            monthly_tokens: 2_000_000,
            demo_daily_requests: 200,
            timeout: Duration::from_secs(45),
            fallback_model: None,
            max_output_tokens: 4096,
            gemini_base_url: DEFAULT_GEMINI_BASE_URL.into(),
            gemini_api_version: "v1beta".into(),
            gemini_api_key: None,
            anthropic_base_url: None,
            anthropic_api_key: None,
            anthropic_fallbacks: true,
        }
    }

    pub fn from_env(environment: &Environment) -> Result<Self, ConfigError> {
        let enabled: bool = parse_or("ASSISTANT_ENABLED", false)?;
        let provider = match optional("ASSISTANT_PROVIDER")
            .unwrap_or_else(|| "gemini".into())
            .to_ascii_lowercase()
            .as_str()
        {
            "gemini" => AssistantProvider::Gemini,
            "anthropic" => AssistantProvider::Anthropic,
            other => {
                return Err(ConfigError::Invalid {
                    name: "ASSISTANT_PROVIDER",
                    reason: format!("unknown provider `{other}` (use gemini or anthropic)"),
                })
            }
        };
        let tier = match optional("ASSISTANT_TIER")
            .unwrap_or_else(|| "free".into())
            .to_ascii_lowercase()
            .as_str()
        {
            "free" => AssistantTier::Free,
            "paid" => AssistantTier::Paid,
            other => {
                return Err(ConfigError::Invalid {
                    name: "ASSISTANT_TIER",
                    reason: format!("unknown tier `{other}` (use free or paid)"),
                })
            }
        };
        let base_model =
            optional("ASSISTANT_MODEL").unwrap_or_else(|| provider.default_model().into());
        let mut actions = Vec::with_capacity(4);
        for action in AssistantAction::ALL {
            let suffix = action.env_suffix();
            let model = optional(&format!("ASSISTANT_MODEL_{suffix}"))
                .unwrap_or_else(|| base_model.clone());
            let effort_name = effort_env_name(action);
            let effort = match optional(effort_name) {
                Some(raw) => Effort::parse(effort_name, &raw)?,
                None => action.default_effort(),
            };
            validate_model(&model)?;
            actions.push(ActionSettings { model, effort });
        }
        let actions: [ActionSettings; 4] = actions.try_into().expect("four actions");
        let fallback_model = fallback_model(provider, optional("ASSISTANT_FALLBACK_MODEL"))?;

        let gemini_base_url = optional("GEMINI_BASE_URL")
            .unwrap_or_else(|| DEFAULT_GEMINI_BASE_URL.into())
            .trim_end_matches('/')
            .to_string();
        let gemini_api_version = optional("GEMINI_API_VERSION").unwrap_or_else(|| "v1beta".into());
        if !matches!(gemini_api_version.as_str(), "v1" | "v1beta" | "v1alpha") {
            return Err(ConfigError::Invalid {
                name: "GEMINI_API_VERSION",
                reason: "use v1, v1beta or v1alpha".into(),
            });
        }
        let anthropic_fallbacks = match optional("ANTHROPIC_FALLBACKS")
            .unwrap_or_else(|| "default".into())
            .to_ascii_lowercase()
            .as_str()
        {
            "default" => true,
            "none" | "off" => false,
            other => {
                return Err(ConfigError::Invalid {
                    name: "ANTHROPIC_FALLBACKS",
                    reason: format!("unknown value `{other}` (use default or none)"),
                })
            }
        };
        let config = Self {
            enabled,
            provider,
            tier,
            allow_free_tier_for_customers: parse_or(
                "ASSISTANT_ALLOW_FREE_TIER_FOR_CUSTOMERS",
                false,
            )?,
            actions,
            sample_values_allowed: parse_or("ASSISTANT_SAMPLE_VALUES_ALLOWED", false)?,
            rate_limit_per_minute: parse_or("ASSISTANT_RATE_LIMIT_PER_MINUTE", 10)?,
            monthly_tokens: parse_or("ASSISTANT_MONTHLY_TOKENS", 2_000_000)?,
            demo_daily_requests: parse_or("ASSISTANT_DEMO_DAILY_REQUESTS", 200)?,
            timeout: Duration::from_secs(parse_or::<u64>("ASSISTANT_TIMEOUT_SECS", 45)?.max(5)),
            fallback_model,
            max_output_tokens: parse_or::<u32>("ASSISTANT_MAX_OUTPUT_TOKENS", 4096)?
                .clamp(256, 32_000),
            gemini_base_url,
            gemini_api_version,
            gemini_api_key: optional("GEMINI_API_KEY").map(Secret::new),
            anthropic_base_url: optional("ANTHROPIC_BASE_URL")
                .map(|u| u.trim_end_matches('/').to_string()),
            anthropic_api_key: optional("ANTHROPIC_API_KEY").map(Secret::new),
            anthropic_fallbacks,
        };
        config.check(environment)?;
        Ok(config)
    }

    /// Start-up checks: an enabled assistant needs its provider's key, and
    /// production endpoints must use HTTPS.
    fn check(&self, environment: &Environment) -> Result<(), ConfigError> {
        if !self.enabled {
            return Ok(());
        }
        match self.provider {
            AssistantProvider::Gemini if self.gemini_api_key.is_none() => {
                return Err(ConfigError::Missing("GEMINI_API_KEY"))
            }
            AssistantProvider::Anthropic if self.anthropic_api_key.is_none() => {
                return Err(ConfigError::Missing("ANTHROPIC_API_KEY"))
            }
            _ => {}
        }
        if environment.is_production() {
            let url = match self.provider {
                AssistantProvider::Gemini => Some(self.gemini_base_url.as_str()),
                AssistantProvider::Anthropic => self.anthropic_base_url.as_deref(),
            };
            if let Some(url) = url {
                if !url.starts_with("https://") {
                    return Err(ConfigError::Invalid {
                        name: match self.provider {
                            AssistantProvider::Gemini => "GEMINI_BASE_URL",
                            AssistantProvider::Anthropic => "ANTHROPIC_BASE_URL",
                        },
                        reason: "must be an https:// URL in production".into(),
                    });
                }
            }
        }
        Ok(())
    }

    pub fn action(&self, action: AssistantAction) -> &ActionSettings {
        let index = AssistantAction::ALL
            .iter()
            .position(|a| *a == action)
            .expect("every action is listed");
        &self.actions[index]
    }

    /// Replaces one action's settings (tests and the eval runner).
    pub fn set_action(&mut self, action: AssistantAction, settings: ActionSettings) {
        let index = AssistantAction::ALL
            .iter()
            .position(|a| *a == action)
            .expect("every action is listed");
        self.actions[index] = settings;
    }

    /// The free tier's data-use terms only suit the demo account and
    /// non-production environments, unless the operator overrides it.
    pub fn tier_allows(&self, environment: &Environment, demo: bool) -> bool {
        match self.tier {
            AssistantTier::Paid => true,
            AssistantTier::Free => {
                demo || !environment.is_production() || self.allow_free_tier_for_customers
            }
        }
    }

    /// Plain-language note on where prompts go, shown before an admin turns
    /// the assistant on.
    pub fn data_notice(&self) -> &'static str {
        match (self.provider, self.tier) {
            (AssistantProvider::Gemini, AssistantTier::Free) => {
                "Requests go to the Google Gemini API free tier. Google may use free-tier prompts and responses to improve its products, and human reviewers may read them. Do not use it with confidential schemas or data."
            }
            (AssistantProvider::Gemini, AssistantTier::Paid) => {
                "Requests go to the Google Gemini API (paid). Google does not use them to improve its products; they are kept for a limited time to detect abuse."
            }
            (AssistantProvider::Anthropic, _) => {
                "Requests go to the Anthropic API. Anthropic does not train models on them by default; they are kept for a limited time under Anthropic's data retention policy."
            }
        }
    }

    /// One line for the start-up log (never a key).
    pub fn describe(&self) -> String {
        format!(
            "provider={} tier={} model={} fallback={} timeout={}s free_tier_for_customers={}",
            self.provider.as_str(),
            self.tier.as_str(),
            self.action(AssistantAction::Explain).model,
            self.fallback_model.as_deref().unwrap_or("none"),
            self.timeout.as_secs(),
            self.allow_free_tier_for_customers
        )
    }
}

fn effort_env_name(action: AssistantAction) -> &'static str {
    match action {
        AssistantAction::Explain => "ASSISTANT_EFFORT_EXPLAIN",
        AssistantAction::Fix => "ASSISTANT_EFFORT_FIX",
        AssistantAction::Ask => "ASSISTANT_EFFORT_ASK",
        AssistantAction::Optimize => "ASSISTANT_EFFORT_OPTIMIZE",
    }
}

/// Model ids end up in URL paths (Gemini), so only safe characters pass.
fn validate_model(model: &str) -> Result<(), ConfigError> {
    let ok = !model.is_empty()
        && model.len() <= 100
        && model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'));
    if ok {
        Ok(())
    } else {
        Err(ConfigError::Invalid {
            name: "ASSISTANT_MODEL",
            reason: format!("`{model}` is not a valid model id"),
        })
    }
}

/// `ASSISTANT_FALLBACK_MODEL`: a model id, `none`/`off`, or unset for the
/// provider's default.
fn fallback_model(
    provider: AssistantProvider,
    raw: Option<String>,
) -> Result<Option<String>, ConfigError> {
    let model = match raw {
        Some(raw) if matches!(raw.to_ascii_lowercase().as_str(), "none" | "off") => None,
        Some(model) => Some(model),
        None => provider.default_fallback_model().map(String::from),
    };
    if let Some(model) = &model {
        validate_model(model)?;
    }
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_model_defaults_per_provider() {
        let gemini = AssistantProvider::Gemini;
        let anthropic = AssistantProvider::Anthropic;
        assert_eq!(
            fallback_model(gemini, None).unwrap().as_deref(),
            Some(DEFAULT_GEMINI_FALLBACK_MODEL)
        );
        assert_eq!(fallback_model(anthropic, None).unwrap(), None);
        assert_eq!(fallback_model(gemini, Some("none".into())).unwrap(), None);
        assert_eq!(fallback_model(gemini, Some("OFF".into())).unwrap(), None);
        assert_eq!(
            fallback_model(anthropic, Some("claude-sonnet-5-5".into()))
                .unwrap()
                .as_deref(),
            Some("claude-sonnet-5-5")
        );
        assert!(fallback_model(gemini, Some("../x".into())).is_err());
    }

    #[test]
    fn free_tier_is_limited_to_demo_and_non_production() {
        let mut c = AssistantConfig::disabled();
        c.tier = AssistantTier::Free;
        let prod = Environment::Production;
        let dev = Environment::Development;
        assert!(c.tier_allows(&dev, false));
        assert!(c.tier_allows(&prod, true));
        assert!(!c.tier_allows(&prod, false));
        c.allow_free_tier_for_customers = true;
        assert!(c.tier_allows(&prod, false));
        c.allow_free_tier_for_customers = false;
        c.tier = AssistantTier::Paid;
        assert!(c.tier_allows(&prod, false));
    }

    #[test]
    fn enabled_needs_the_provider_key() {
        let mut c = AssistantConfig::disabled();
        assert!(c.check(&Environment::Production).is_ok());
        c.enabled = true;
        assert!(matches!(
            c.check(&Environment::Development),
            Err(ConfigError::Missing("GEMINI_API_KEY"))
        ));
        c.gemini_api_key = Some(Secret::new("k"));
        assert!(c.check(&Environment::Development).is_ok());
        c.provider = AssistantProvider::Anthropic;
        assert!(matches!(
            c.check(&Environment::Development),
            Err(ConfigError::Missing("ANTHROPIC_API_KEY"))
        ));
        c.anthropic_api_key = Some(Secret::new("k"));
        assert!(c.check(&Environment::Production).is_ok());
        c.anthropic_base_url = Some("http://127.0.0.1:9".into());
        assert!(c.check(&Environment::Production).is_err());
        assert!(c.check(&Environment::Development).is_ok());
    }

    #[test]
    fn secrets_are_not_printed() {
        let mut c = AssistantConfig::disabled();
        c.gemini_api_key = Some(Secret::new("AIza-very-secret"));
        let debug = format!("{c:?}");
        assert!(!debug.contains("very-secret"));
        assert!(!c.describe().contains("very-secret"));
    }

    #[test]
    fn model_ids_are_checked() {
        assert!(validate_model("gemini-3.8-flash").is_ok());
        assert!(validate_model("claude-opus-5-5").is_ok());
        assert!(validate_model("../x").is_err());
        assert!(validate_model("a b").is_err());
        assert!(validate_model("").is_err());
    }

    #[test]
    fn actions_have_their_own_settings() {
        let mut c = AssistantConfig::disabled();
        assert_eq!(c.action(AssistantAction::Explain).effort, Effort::Low);
        assert_eq!(c.action(AssistantAction::Optimize).effort, Effort::High);
        c.set_action(
            AssistantAction::Fix,
            ActionSettings {
                model: "m".into(),
                effort: Effort::High,
            },
        );
        assert_eq!(c.action(AssistantAction::Fix).model, "m");
        assert_eq!(c.action(AssistantAction::Ask).model, DEFAULT_GEMINI_MODEL);
    }
}
