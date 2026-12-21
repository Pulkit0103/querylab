//! Personal API tokens and what each scope may call.

use axum::http::Method;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    errors::AppError,
    utils::validation::{Validate, Validator},
};

/// Every API token starts with this, so it can be told from a session token.
pub const TOKEN_PREFIX: &str = "ql_pat_";
pub const MAX_TOKENS_PER_USER: i64 = 25;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum TokenScope {
    /// Reads only.
    Read,
    /// Reads, plus running queries (read-only unless the connection allows writes).
    Query,
    /// Everything a session may do, except the routes no token may call.
    Write,
}

impl TokenScope {
    pub fn as_str(self) -> &'static str {
        match self {
            TokenScope::Read => "read",
            TokenScope::Query => "query",
            TokenScope::Write => "write",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "read" => Some(TokenScope::Read),
            "query" => Some(TokenScope::Query),
            "write" => Some(TokenScope::Write),
            _ => None,
        }
    }
}

/// Routes (below `/api`) no token may call, whatever its scope: account
/// security, tokens and access management stay with an interactive session.
const NEVER: &[&str] = &[
    "/auth/logout",
    "/auth/security",
    "/auth/password",
    "/auth/sessions",
    "/auth/sessions/{id}",
    "/auth/2fa/enroll",
    "/auth/2fa/verify",
    "/auth/2fa/disable",
    "/auth/2fa/recovery-codes",
    "/api-tokens",
    "/api-tokens/{id}",
    "/workspaces/{id}/members/{user_id}",
    "/workspaces/{id}/invitations",
    "/workspaces/{id}/invitations/{invitation_id}",
    "/invitations/{token}/accept",
    "/connections/{id}/grants/{user_id}",
];

/// Changes a `query` token may make: running and exporting, nothing else.
const QUERY_WRITES: &[(&str, &str)] = &[
    ("POST", "/query/execute"),
    ("POST", "/query/explain"),
    ("POST", "/query/{execution_id}/cancel"),
    ("POST", "/connections/{id}/data/browse"),
    ("POST", "/connections/{id}/data/preview"),
    ("POST", "/connections/{id}/data/export"),
    ("POST", "/connections/{id}/exports"),
    ("POST", "/dashboards/{id}/widgets/{widget_id}/run"),
    ("POST", "/assistant/explain"),
    ("POST", "/assistant/fix"),
];

/// Whether a token with `scope` may call `route` (the matched route, with or
/// without the `/api` prefix; `None` when no route matched).
pub fn token_allows(scope: TokenScope, method: &Method, route: Option<&str>) -> bool {
    let route = route.map(|r| r.strip_prefix("/api").unwrap_or(r));
    // The admin console is for interactive sessions only.
    if route.is_some_and(|r| NEVER.contains(&r) || r.starts_with("/admin/")) {
        return false;
    }
    let read = *method == Method::GET || *method == Method::HEAD;
    match scope {
        TokenScope::Read => read,
        TokenScope::Query => {
            read || route.is_some_and(|r| {
                QUERY_WRITES
                    .iter()
                    .any(|(m, path)| *m == method.as_str() && *path == r)
            })
        }
        TokenScope::Write => true,
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateToken {
    pub name: String,
    pub scope: TokenScope,
    /// Days until the token stops working; none means it never expires.
    #[serde(default)]
    pub expires_in_days: Option<i32>,
}

impl Validate for CreateToken {
    fn validate(&self) -> Result<(), AppError> {
        let mut v = Validator::new();
        v.length("name", self.name.trim(), 1, 100);
        if let Some(d) = self.expires_in_days {
            v.check(
                (1..=365).contains(&d),
                "expires_in_days",
                "must be 1 to 365",
            );
        }
        v.finish()
    }
}

/// A token as its owner sees it (never the secret).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ApiToken {
    pub id: Uuid,
    pub name: String,
    pub prefix: String,
    pub scope: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// Returned once, at creation.
#[derive(Debug, Serialize)]
pub struct CreatedToken {
    #[serde(flatten)]
    pub token: ApiToken,
    pub secret: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_limit_what_a_token_calls() {
        let get = Method::GET;
        let post = Method::POST;
        let delete = Method::DELETE;
        let read = TokenScope::Read;
        let query = TokenScope::Query;
        let write = TokenScope::Write;

        assert!(token_allows(read, &get, Some("/api/connections")));
        assert!(!token_allows(read, &post, Some("/api/query/execute")));
        assert!(token_allows(query, &post, Some("/api/query/execute")));
        assert!(token_allows(
            query,
            &post,
            Some("/api/dashboards/{id}/widgets/{widget_id}/run")
        ));
        assert!(!token_allows(query, &post, Some("/api/queries")));
        assert!(token_allows(query, &post, Some("/api/assistant/fix")));
        assert!(!token_allows(read, &post, Some("/api/assistant/explain")));
        assert!(!token_allows(
            query,
            &Method::PUT,
            Some("/api/workspaces/{id}/assistant")
        ));
        assert!(!token_allows(query, &delete, Some("/api/connections/{id}")));
        assert!(token_allows(write, &post, Some("/api/queries")));
        assert!(token_allows(write, &delete, Some("/api/connections/{id}")));
        // Unknown routes: reads only.
        assert!(token_allows(read, &get, None));
        assert!(!token_allows(query, &post, None));
    }

    #[test]
    fn no_token_manages_security_tokens_or_access() {
        for scope in [TokenScope::Read, TokenScope::Query, TokenScope::Write] {
            for (method, route) in [
                (Method::GET, "/api/api-tokens"),
                (Method::POST, "/api/api-tokens"),
                (Method::DELETE, "/api/api-tokens/{id}"),
                (Method::POST, "/api/auth/password"),
                (Method::GET, "/api/auth/sessions"),
                (Method::POST, "/api/auth/2fa/disable"),
                (Method::POST, "/api/workspaces/{id}/invitations"),
                (Method::PUT, "/api/connections/{id}/grants/{user_id}"),
                (Method::POST, "/api/invitations/{token}/accept"),
            ] {
                assert!(
                    !token_allows(scope, &method, Some(route)),
                    "{scope:?} {method} {route}"
                );
            }
        }
    }

    #[test]
    fn create_requests_are_validated() {
        let ok: CreateToken =
            serde_json::from_value(serde_json::json!({ "name": "CI", "scope": "query" })).unwrap();
        assert!(ok.validate().is_ok());
        let bad: CreateToken = serde_json::from_value(
            serde_json::json!({ "name": " ", "scope": "read", "expires_in_days": 0 }),
        )
        .unwrap();
        assert!(bad.validate().is_err());
        assert!(serde_json::from_value::<CreateToken>(
            serde_json::json!({ "name": "x", "scope": "admin" })
        )
        .is_err());
    }
}
