//! Runtime configuration loaded from environment variables.
//!
//! Every value has a safe default for local development except secrets, which
//! must be provided explicitly. Production refuses the published dev key.

use std::{env, net::SocketAddr, time::Duration};

use thiserror::Error;

use crate::utils::crypto::EncryptionKey;

pub mod assistant;

pub use assistant::AssistantConfig;

/// Development-only key published in `.env.example`. Never valid in production.
pub const DEV_ENCRYPTION_KEY: &str = "ngSxD0iS9jusyKYm69L1zh9617mM1Y9WJ8TeX3N0TrU=";

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing required environment variable `{0}`")]
    Missing(&'static str),
    #[error("invalid value for `{name}`: {reason}")]
    Invalid { name: &'static str, reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Environment {
    Development,
    Production,
}

impl Environment {
    pub fn is_production(&self) -> bool {
        matches!(self, Environment::Production)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogFormat {
    Pretty,
    Json,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub environment: Environment,
    pub bind_addr: SocketAddr,
    /// Connection string for the application metadata database.
    pub database_url: String,
    pub database_max_connections: u32,
    /// Idle connections kept open to avoid connect latency on requests.
    pub database_min_connections: u32,
    /// How long a request waits for a free metadata connection.
    pub database_acquire_timeout: Duration,
    /// Idle connections above the minimum are closed after this long.
    pub database_idle_timeout: Duration,
    /// Connections are recycled after this long (picks up failovers/DNS changes).
    pub database_max_lifetime: Duration,
    pub run_migrations: bool,
    /// Origins allowed to call the API directly (CORS). Same-origin proxying
    /// through the frontend does not require CORS.
    pub cors_origins: Vec<String>,
    pub log_format: LogFormat,
    pub request_timeout: Duration,
    /// Key used to encrypt new credentials.
    pub encryption_key: EncryptionKey,
    /// Older keys still accepted for decryption during rotation.
    pub previous_encryption_keys: Vec<EncryptionKey>,
    /// Sliding session lifetime.
    pub session_ttl: Duration,
    /// Hard cap on a session's lifetime regardless of activity.
    pub session_absolute_max: Duration,
    /// Mark the session cookie `Secure` (and use the `__Host-` prefix).
    pub cookie_secure: bool,
    /// Number of trusted reverse proxies appending to `X-Forwarded-For`.
    pub trusted_proxy_hops: usize,
    /// Login/registration attempts allowed per minute per IP and per account.
    pub auth_rate_limit_per_minute: u32,
    /// Permit target databases on private/loopback networks (development only).
    pub allow_private_networks: bool,
    /// Timeout for establishing a connection to a target database.
    pub target_connect_timeout: Duration,
    /// Connection tests and schema/query connections allowed per user per minute.
    pub target_connect_rate_limit_per_minute: u32,
    /// Default and maximum statement timeouts for user queries.
    pub query_default_timeout: Duration,
    pub query_max_timeout: Duration,
    /// Default and maximum rows returned per execution.
    pub query_default_max_rows: usize,
    pub query_max_rows: usize,
    /// Query executions allowed per user per minute.
    pub query_rate_limit_per_minute: u32,
    /// Simultaneous executions allowed per user.
    pub max_concurrent_queries_per_user: usize,
    /// Largest file accepted by an import.
    pub import_max_bytes: usize,
    /// Upload bytes held in memory across all imports at once.
    pub import_memory_budget: usize,
    /// Allow mock data on connections marked as production (never by default).
    pub mock_data_allow_production: bool,
    /// Public URL of the web app, used in links sent by email.
    pub app_base_url: String,
    pub email: EmailConfig,
    /// Bearer token for `GET /metrics`; the endpoint is disabled without one.
    pub metrics_token: Option<String>,
    /// ERROR-level events are posted here as JSON (rate limited).
    pub error_webhook_url: Option<String>,
    /// Audit events older than this are purged; 0 keeps them forever.
    pub audit_retention_days: u32,
    /// Redis for state shared by several API instances (rate limits and
    /// running executions). Without it, state is per instance.
    pub redis_url: Option<String>,
    /// Key prefix in Redis, so deployments can share a server.
    pub redis_prefix: String,
    /// The AI SQL assistant.
    pub assistant: AssistantConfig,
}

/// How emails (password resets, invitations) are delivered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmailConfig {
    /// Not configured: features that need email are unavailable.
    Disabled,
    /// Development only: messages are written to the log.
    Log,
    Resend {
        api_key: String,
        from: String,
    },
}

impl EmailConfig {
    pub fn is_enabled(&self) -> bool {
        !matches!(self, EmailConfig::Disabled)
    }
}

fn load_email(environment: &Environment) -> Result<EmailConfig, ConfigError> {
    let provider = env::var("EMAIL_PROVIDER").unwrap_or_default();
    match provider.trim() {
        "" if environment.is_production() => Ok(EmailConfig::Disabled),
        "" | "log" if !environment.is_production() => Ok(EmailConfig::Log),
        "none" | "disabled" => Ok(EmailConfig::Disabled),
        "log" => Err(ConfigError::Invalid {
            name: "EMAIL_PROVIDER",
            reason: "`log` writes reset links to the logs and is refused in production".into(),
        }),
        "resend" => {
            let api_key = env::var("RESEND_API_KEY")
                .ok()
                .filter(|k| !k.trim().is_empty())
                .ok_or(ConfigError::Missing("RESEND_API_KEY"))?;
            let from = env::var("EMAIL_FROM")
                .ok()
                .filter(|f| !f.trim().is_empty())
                .ok_or(ConfigError::Missing("EMAIL_FROM"))?;
            Ok(EmailConfig::Resend {
                api_key: api_key.trim().to_string(),
                from: from.trim().to_string(),
            })
        }
        other => Err(ConfigError::Invalid {
            name: "EMAIL_PROVIDER",
            reason: format!("unknown provider `{other}` (use resend, log or none)"),
        }),
    }
}

fn optional(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let environment = match env::var("APP_ENV").unwrap_or_default().as_str() {
            "production" | "prod" => Environment::Production,
            _ => Environment::Development,
        };

        let host = env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let port: u16 = parse_or("PORT", 8080)?;
        let bind_addr: SocketAddr =
            format!("{host}:{port}")
                .parse()
                .map_err(|e: std::net::AddrParseError| ConfigError::Invalid {
                    name: "HOST/PORT",
                    reason: e.to_string(),
                })?;

        let database_url =
            env::var("DATABASE_URL").map_err(|_| ConfigError::Missing("DATABASE_URL"))?;

        let cors_origins = env::var("CORS_ORIGINS")
            .unwrap_or_else(|_| "http://localhost:3000".to_string())
            .split(',')
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let log_format = match env::var("LOG_FORMAT").unwrap_or_default().as_str() {
            "json" => LogFormat::Json,
            "pretty" => LogFormat::Pretty,
            _ if environment.is_production() => LogFormat::Json,
            _ => LogFormat::Pretty,
        };

        let (encryption_key, previous_encryption_keys) = load_encryption_keys(&environment)?;
        let cookie_secure = parse_or("COOKIE_SECURE", environment.is_production())?;
        let request_timeout = Duration::from_secs(parse_or("REQUEST_TIMEOUT_SECS", 120)?);
        // Queries must finish (or time out) before the HTTP request does.
        let query_max_timeout = Duration::from_secs(parse_or("QUERY_MAX_TIMEOUT_SECS", 300)?)
            .min(request_timeout.saturating_sub(Duration::from_secs(5)))
            .max(Duration::from_secs(1));
        let query_default_timeout =
            Duration::from_secs(parse_or("QUERY_TIMEOUT_SECS", 30)?).min(query_max_timeout);
        let query_max_rows: usize = parse_or("QUERY_MAX_ROWS", 10_000)?;
        let allow_private_networks: bool = parse_or("ALLOW_PRIVATE_NETWORKS", false)?;
        let email = load_email(&environment)?;
        let mut assistant = AssistantConfig::from_env(&environment)?;
        // Like queries, an assistant request must end before the HTTP request.
        assistant.timeout = assistant
            .timeout
            .min(request_timeout.saturating_sub(Duration::from_secs(5)))
            .max(Duration::from_secs(5));
        let metrics_token = optional("METRICS_TOKEN");
        if metrics_token.as_ref().is_some_and(|t| t.len() < 16) {
            return Err(ConfigError::Invalid {
                name: "METRICS_TOKEN",
                reason: "must be at least 16 characters".into(),
            });
        }
        let import_max_bytes: usize = parse_or("IMPORT_MAX_BYTES", 50 * 1024 * 1024)?;
        if import_max_bytes == 0 {
            return Err(ConfigError::Invalid {
                name: "IMPORT_MAX_BYTES",
                reason: "must be greater than zero".into(),
            });
        }
        if allow_private_networks && environment.is_production() {
            eprintln!(
                "warning: ALLOW_PRIVATE_NETWORKS=true in production lets users reach internal network addresses"
            );
        }

        Ok(Self {
            environment,
            bind_addr,
            database_url,
            database_max_connections: parse_or("DATABASE_MAX_CONNECTIONS", 10)?,
            database_min_connections: parse_or("DATABASE_MIN_CONNECTIONS", 2)?,
            database_acquire_timeout: Duration::from_secs(parse_or(
                "DATABASE_ACQUIRE_TIMEOUT_SECS",
                10,
            )?),
            database_idle_timeout: Duration::from_secs(parse_or(
                "DATABASE_IDLE_TIMEOUT_SECS",
                300,
            )?),
            database_max_lifetime: Duration::from_secs(parse_or(
                "DATABASE_MAX_LIFETIME_SECS",
                1800,
            )?),
            run_migrations: parse_or("RUN_MIGRATIONS", true)?,
            cors_origins,
            log_format,
            request_timeout,
            encryption_key,
            previous_encryption_keys,
            session_ttl: Duration::from_secs(parse_or::<u64>("SESSION_TTL_HOURS", 168)? * 3600),
            session_absolute_max: Duration::from_secs(
                parse_or::<u64>("SESSION_MAX_AGE_DAYS", 30)? * 86_400,
            ),
            cookie_secure,
            trusted_proxy_hops: parse_or("TRUSTED_PROXY_HOPS", 0)?,
            auth_rate_limit_per_minute: parse_or("AUTH_RATE_LIMIT_PER_MINUTE", 10)?,
            allow_private_networks,
            target_connect_timeout: Duration::from_secs(parse_or(
                "TARGET_CONNECT_TIMEOUT_SECS",
                10,
            )?),
            target_connect_rate_limit_per_minute: parse_or(
                "TARGET_CONNECT_RATE_LIMIT_PER_MINUTE",
                60,
            )?,
            query_default_timeout,
            query_max_timeout,
            query_default_max_rows: parse_or::<usize>("QUERY_DEFAULT_MAX_ROWS", 1_000)?
                .min(query_max_rows),
            query_max_rows,
            query_rate_limit_per_minute: parse_or("QUERY_RATE_LIMIT_PER_MINUTE", 120)?,
            max_concurrent_queries_per_user: parse_or("MAX_CONCURRENT_QUERIES_PER_USER", 3)?,
            import_max_bytes,
            import_memory_budget: parse_or("IMPORT_MEMORY_BUDGET_BYTES", 3 * import_max_bytes)?
                .max(import_max_bytes),
            mock_data_allow_production: parse_or("MOCK_DATA_ALLOW_PRODUCTION", false)?,
            app_base_url: optional("APP_BASE_URL")
                .unwrap_or_else(|| "http://localhost:3000".into())
                .trim_end_matches('/')
                .to_string(),
            email,
            metrics_token,
            error_webhook_url: optional("ERROR_WEBHOOK_URL"),
            audit_retention_days: parse_or("AUDIT_RETENTION_DAYS", 365)?,
            redis_url: optional("REDIS_URL"),
            redis_prefix: optional("REDIS_PREFIX").unwrap_or_else(|| "querylab".into()),
            assistant,
        })
    }

    /// Defaults for tests: development mode with the dev encryption key.
    #[doc(hidden)]
    pub fn for_tests(database_url: &str) -> Self {
        Self {
            environment: Environment::Development,
            bind_addr: "127.0.0.1:0".parse().expect("valid addr"),
            database_url: database_url.to_string(),
            database_max_connections: 5,
            database_min_connections: 0,
            database_acquire_timeout: Duration::from_secs(10),
            database_idle_timeout: Duration::from_secs(300),
            database_max_lifetime: Duration::from_secs(1800),
            run_migrations: true,
            cors_origins: vec!["http://localhost:3000".into()],
            log_format: LogFormat::Pretty,
            // Generous: per-test databases can be slow to provision under load.
            request_timeout: Duration::from_secs(120),
            encryption_key: EncryptionKey::from_base64(1, DEV_ENCRYPTION_KEY)
                .expect("dev key is valid"),
            previous_encryption_keys: Vec::new(),
            session_ttl: Duration::from_secs(7 * 86_400),
            session_absolute_max: Duration::from_secs(30 * 86_400),
            cookie_secure: false,
            trusted_proxy_hops: 0,
            auth_rate_limit_per_minute: 1000,
            // Tests connect to a local PostgreSQL; SSRF tests opt back in.
            allow_private_networks: true,
            target_connect_timeout: Duration::from_secs(10),
            target_connect_rate_limit_per_minute: 1000,
            query_default_timeout: Duration::from_secs(30),
            query_max_timeout: Duration::from_secs(60),
            query_default_max_rows: 1000,
            query_max_rows: 10_000,
            query_rate_limit_per_minute: 1000,
            max_concurrent_queries_per_user: 5,
            import_max_bytes: 50 * 1024 * 1024,
            import_memory_budget: 150 * 1024 * 1024,
            mock_data_allow_production: false,
            app_base_url: "http://localhost:3000".into(),
            email: EmailConfig::Log,
            metrics_token: None,
            error_webhook_url: None,
            audit_retention_days: 365,
            redis_url: None,
            redis_prefix: "querylab".into(),
            assistant: AssistantConfig::disabled(),
        }
    }
}

fn load_encryption_keys(
    environment: &Environment,
) -> Result<(EncryptionKey, Vec<EncryptionKey>), ConfigError> {
    let raw = env::var("ENCRYPTION_KEY").map_err(|_| ConfigError::Missing("ENCRYPTION_KEY"))?;
    if environment.is_production() && raw.trim() == DEV_ENCRYPTION_KEY {
        return Err(ConfigError::Invalid {
            name: "ENCRYPTION_KEY",
            reason: "the development key must not be used in production".into(),
        });
    }
    let key_id: u8 = parse_or("ENCRYPTION_KEY_ID", 1)?;
    let primary = EncryptionKey::from_base64(key_id, &raw).map_err(|e| ConfigError::Invalid {
        name: "ENCRYPTION_KEY",
        reason: e.to_string(),
    })?;

    // Format: "<id>:<base64>,<id>:<base64>"
    let mut previous = Vec::new();
    if let Ok(list) = env::var("ENCRYPTION_PREVIOUS_KEYS") {
        for entry in list.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            let (id, key) = entry.split_once(':').ok_or(ConfigError::Invalid {
                name: "ENCRYPTION_PREVIOUS_KEYS",
                reason: "entries must look like `<id>:<base64 key>`".into(),
            })?;
            let id: u8 = id.trim().parse().map_err(|_| ConfigError::Invalid {
                name: "ENCRYPTION_PREVIOUS_KEYS",
                reason: format!("invalid key id `{id}`"),
            })?;
            if id == key_id {
                return Err(ConfigError::Invalid {
                    name: "ENCRYPTION_PREVIOUS_KEYS",
                    reason: format!("key id {id} is already the primary key id"),
                });
            }
            previous.push(EncryptionKey::from_base64(id, key).map_err(|e| {
                ConfigError::Invalid {
                    name: "ENCRYPTION_PREVIOUS_KEYS",
                    reason: e.to_string(),
                }
            })?);
        }
    }
    Ok((primary, previous))
}

/// Parses an optional environment variable, falling back to `default` when unset.
pub(crate) fn parse_or<T>(name: &'static str, default: T) -> Result<T, ConfigError>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    match env::var(name) {
        Ok(raw) if !raw.trim().is_empty() => {
            raw.trim()
                .parse()
                .map_err(|e: T::Err| ConfigError::Invalid {
                    name,
                    reason: e.to_string(),
                })
        }
        _ => Ok(default),
    }
}
