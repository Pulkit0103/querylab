//! Accounts and sessions.
//!
//! Sessions are opaque 256-bit random tokens. Only their SHA-256 digest is
//! stored, so a database leak does not reveal usable tokens. Expiry slides on
//! activity but is capped by an absolute lifetime.
//!
//! Accounts with two-factor authentication sign in in two steps: a correct
//! password yields a short-lived challenge (also a random token stored as a
//! hash), which a TOTP or recovery code turns into a session.

use std::sync::OnceLock;

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::{
    database::{account, sessions, users},
    errors::{AppError, AppResult},
    models::{
        auth::{LoginRequest, RegisterRequest},
        user::UserResponse,
    },
    services::{
        account::verify_second_factor,
        audit::{self, AuditEvent},
    },
    state::AppState,
};

/// Refresh `last_seen_at`/expiry at most this often per session.
const TOUCH_INTERVAL_SECS: i64 = 300;
/// Time to enter the second factor after a correct password.
const CHALLENGE_TTL_MINUTES: i64 = 5;
/// Codes accepted per challenge before it is spent.
pub const CHALLENGE_ATTEMPTS: i32 = 5;

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub session_id: Uuid,
    pub email: String,
    pub display_name: Option<String>,
    /// The shared demo account: limited to what `services::demo` allows.
    pub demo: bool,
    /// Set when the request used an API token rather than a session.
    pub token_scope: Option<crate::models::api_tokens::TokenScope>,
}

/// Demo sessions are short: the account is shared and reset daily.
const DEMO_SESSION_HOURS: i64 = 12;

pub struct IssuedSession {
    pub token: Zeroizing<String>,
    pub expires_at: DateTime<Utc>,
}

/// Result of a password check.
pub enum LoginOutcome {
    Session(UserResponse, IssuedSession),
    /// The account has 2FA: finish with `POST /auth/login/2fa`.
    TwoFactor {
        challenge: Zeroizing<String>,
    },
}

/// Refusal for a suspended account.
pub fn suspended() -> AppError {
    AppError::Forbidden(
        "This account is suspended. Contact the QueryLab administrators if you think this is a mistake."
            .into(),
    )
}

pub fn generate_token() -> Zeroizing<String> {
    use argon2::password_hash::rand_core::RngCore;
    let mut bytes = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(bytes.as_mut());
    Zeroizing::new(URL_SAFE_NO_PAD.encode(bytes.as_ref()))
}

pub fn hash_token(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

pub(crate) async fn hash_password(password: Zeroizing<String>) -> AppResult<String> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| AppError::internal(format!("password hashing failed: {e}")))
    })
    .await
    .map_err(|e| AppError::internal(format!("hashing task failed: {e}")))?
}

pub(crate) async fn verify_password(password: Zeroizing<String>, hash: String) -> AppResult<bool> {
    tokio::task::spawn_blocking(move || {
        let parsed = PasswordHash::new(&hash)
            .map_err(|e| AppError::internal(format!("stored password hash is invalid: {e}")))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await
    .map_err(|e| AppError::internal(format!("verification task failed: {e}")))?
}

/// Hash verified when the email is unknown, so response time does not reveal
/// whether an account exists.
pub(crate) fn dummy_hash() -> &'static str {
    static DUMMY: OnceLock<String> = OnceLock::new();
    DUMMY.get_or_init(|| {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(b"querylab-timing-equaliser", &salt)
            .expect("hashing a constant succeeds")
            .to_string()
    })
}

pub struct AuthService<'a> {
    state: &'a AppState,
}

impl<'a> AuthService<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    pub(crate) async fn issue_session(
        &self,
        user_id: Uuid,
        user_agent: Option<&str>,
        demo: bool,
    ) -> AppResult<IssuedSession> {
        let token = generate_token();
        let (ttl, ua, ip) = if demo {
            // Everyone shares the demo account and could list its sessions:
            // store no client details for it.
            (
                self.ttl().min(ChronoDuration::hours(DEMO_SESSION_HOURS)),
                None,
                None,
            )
        } else {
            (
                self.ttl(),
                user_agent.map(|s| s.chars().take(255).collect::<String>()),
                audit::current().ip,
            )
        };
        let expires_at = Utc::now() + ttl;
        sessions::insert(
            &self.state.db,
            Uuid::new_v4(),
            user_id,
            &hash_token(&token),
            expires_at,
            ua.as_deref(),
            ip.as_deref(),
        )
        .await?;
        Ok(IssuedSession { token, expires_at })
    }

    fn ttl(&self) -> ChronoDuration {
        ChronoDuration::from_std(self.state.config.session_ttl).unwrap_or(ChronoDuration::days(7))
    }

    fn absolute_max(&self) -> ChronoDuration {
        ChronoDuration::from_std(self.state.config.session_absolute_max)
            .unwrap_or(ChronoDuration::days(30))
    }

    pub async fn register(
        &self,
        req: RegisterRequest,
        user_agent: Option<&str>,
    ) -> AppResult<(UserResponse, IssuedSession)> {
        let email = req.email.trim().to_string();
        let display_name = req
            .display_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let hash = hash_password(req.password).await?;
        let user = users::insert(
            &self.state.db,
            Uuid::new_v4(),
            &email,
            &hash,
            display_name.as_deref(),
        )
        .await
        .map_err(|e| match AppError::from(e) {
            AppError::Conflict(_) => {
                AppError::Conflict("an account with this email already exists".into())
            }
            other => other,
        })?;
        tracing::info!(user_id = %user.id, "user registered");
        crate::database::workspaces::ensure_personal(&self.state.db, user.id).await?;
        audit::record(
            &self.state.db,
            AuditEvent::new(Some(user.id), "auth.registered"),
        )
        .await;
        let session = self.issue_session(user.id, user_agent, false).await?;
        Ok((UserResponse::from(&user), session))
    }

    /// One-click sign-in to the demo account, when one is set up.
    pub async fn login_demo(&self) -> AppResult<(UserResponse, IssuedSession)> {
        let db = &self.state.db;
        let user = users::find_demo(db)
            .await?
            .ok_or(AppError::NotFound("demo account"))?;
        // A demo set up moments ago gets its examples on the first visit.
        if let Err(err) = crate::services::demo::ensure_examples(self.state, user.id).await {
            tracing::warn!(error = %err, "could not add the demo examples");
        }
        let session = self.issue_session(user.id, None, true).await?;
        audit::record(db, AuditEvent::new(Some(user.id), "auth.demo_login")).await;
        Ok((UserResponse::from(&user), session))
    }

    pub async fn login(
        &self,
        req: LoginRequest,
        user_agent: Option<&str>,
    ) -> AppResult<LoginOutcome> {
        let db = &self.state.db;
        let user = users::find_by_email(db, req.email.trim()).await?;
        let Some(user) = user else {
            // Equalise timing with the "wrong password" path.
            let _ = verify_password(req.password, dummy_hash().to_string()).await;
            audit::record(
                db,
                AuditEvent::new(None, "auth.login_failed")
                    .detail(json!({ "email": req.email.trim().to_lowercase(), "reason": "unknown account" })),
            )
            .await;
            return Err(AppError::InvalidCredentials);
        };
        if !verify_password(req.password, user.password_hash.clone()).await? {
            tracing::info!(user_id = %user.id, "failed login");
            audit::record(
                db,
                AuditEvent::new(Some(user.id), "auth.login_failed")
                    .detail(json!({ "reason": "wrong password" })),
            )
            .await;
            return Err(AppError::InvalidCredentials);
        }
        // Only after the right password, so suspension does not reveal accounts.
        if user.suspended_at.is_some() {
            audit::record(
                db,
                AuditEvent::new(Some(user.id), "auth.login_failed")
                    .detail(json!({ "reason": "suspended" })),
            )
            .await;
            return Err(suspended());
        }
        if user.totp_enabled_at.is_some() {
            let challenge = generate_token();
            let ua = user_agent.map(|s| s.chars().take(255).collect::<String>());
            account::insert_challenge(
                db,
                user.id,
                &hash_token(&challenge),
                Utc::now() + ChronoDuration::minutes(CHALLENGE_TTL_MINUTES),
                ua.as_deref(),
            )
            .await?;
            return Ok(LoginOutcome::TwoFactor { challenge });
        }
        let session = self
            .issue_session(user.id, user_agent, user.is_demo)
            .await?;
        tracing::info!(user_id = %user.id, "user logged in");
        audit::record(db, AuditEvent::new(Some(user.id), "auth.login")).await;
        Ok(LoginOutcome::Session(UserResponse::from(&user), session))
    }

    /// Second sign-in step: a TOTP or recovery code for a live challenge.
    pub async fn login_second_factor(
        &self,
        challenge: &str,
        code: &str,
        user_agent: Option<&str>,
    ) -> AppResult<(UserResponse, IssuedSession)> {
        let db = &self.state.db;
        let hash = hash_token(challenge);
        let user_id = account::attempt_challenge(db, &hash, CHALLENGE_ATTEMPTS)
            .await?
            .ok_or(AppError::Unauthorized)?;
        if !verify_second_factor(self.state, user_id, code).await? {
            audit::record(
                db,
                AuditEvent::new(Some(user_id), "auth.login_failed")
                    .detail(json!({ "reason": "wrong second factor" })),
            )
            .await;
            return Err(AppError::validation("code", "the code is not valid"));
        }
        account::delete_challenge(db, &hash).await?;
        let user = users::find_by_id(db, user_id)
            .await?
            .ok_or(AppError::Unauthorized)?;
        if user.suspended_at.is_some() {
            return Err(suspended());
        }
        let session = self
            .issue_session(user.id, user_agent, user.is_demo)
            .await?;
        audit::record(
            db,
            AuditEvent::new(Some(user.id), "auth.login").detail(json!({ "two_factor": true })),
        )
        .await;
        Ok((UserResponse::from(&user), session))
    }

    pub async fn logout(&self, user: &AuthUser) -> AppResult<()> {
        sessions::delete(&self.state.db, user.session_id).await?;
        audit::record(
            &self.state.db,
            AuditEvent::new(Some(user.user_id), "auth.logout"),
        )
        .await;
        Ok(())
    }

    /// Resolves a bearer token to a user, extending the session on activity.
    pub async fn authenticate(&self, token: &str) -> AppResult<Option<AuthUser>> {
        // Tokens are 43 base64url chars; reject anything implausible early.
        if token.is_empty() || token.len() > 128 {
            return Ok(None);
        }
        let Some(session) = sessions::find_active(&self.state.db, &hash_token(token)).await? else {
            return Ok(None);
        };

        let now = Utc::now();
        if (now - session.last_seen_at).num_seconds() >= TOUCH_INTERVAL_SECS {
            let hard_limit = session.created_at + self.absolute_max();
            let expires_at = (now + self.ttl()).min(hard_limit);
            sessions::extend(&self.state.db, session.session_id, expires_at).await?;
        }

        Ok(Some(AuthUser {
            user_id: session.user_id,
            session_id: session.session_id,
            email: session.email,
            display_name: session.display_name,
            demo: session.is_demo,
            token_scope: None,
        }))
    }
}

/// Removes expired sessions, challenges and reset links periodically.
pub fn spawn_session_cleanup(db: sqlx::PgPool) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(3600));
        loop {
            interval.tick().await;
            match sessions::delete_expired(&db).await {
                Ok(n) if n > 0 => tracing::info!(removed = n, "expired sessions removed"),
                Ok(_) => {}
                Err(e) => tracing::warn!(error = %e, "session cleanup failed"),
            }
            if let Err(e) = account::delete_expired(&db).await {
                tracing::warn!(error = %e, "challenge cleanup failed");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_and_url_safe() {
        let a = generate_token();
        let b = generate_token();
        assert_ne!(*a, *b);
        assert_eq!(a.len(), 43);
        assert!(a
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    }

    #[test]
    fn token_hash_is_stable_sha256() {
        assert_eq!(hash_token("abc"), hash_token("abc"));
        assert_ne!(hash_token("abc"), hash_token("abd"));
    }

    #[tokio::test]
    async fn password_hash_round_trip() {
        let hash = hash_password(Zeroizing::new("correct horse battery".into()))
            .await
            .unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(
            verify_password(Zeroizing::new("correct horse battery".into()), hash.clone())
                .await
                .unwrap()
        );
        assert!(!verify_password(Zeroizing::new("wrong".into()), hash)
            .await
            .unwrap());
    }
}
