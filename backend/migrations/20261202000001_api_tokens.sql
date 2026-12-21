-- Phase 15: personal API tokens.
--
-- A token acts as its owner for scripts and integrations, limited by a scope
-- (read, query or write) and never allowed to manage tokens, account
-- security or access. Only a SHA-256 hash is stored; the token is shown once.

CREATE TABLE api_tokens (
    id            uuid PRIMARY KEY,
    user_id       uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name          text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    token_hash    bytea NOT NULL UNIQUE,
    -- First characters of the token, to recognise it in the list.
    prefix        text NOT NULL,
    scope         text NOT NULL CHECK (scope IN ('read', 'query', 'write')),
    expires_at    timestamptz,
    last_used_at  timestamptz,
    revoked_at    timestamptz,
    created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX api_tokens_user_idx ON api_tokens (user_id, created_at DESC);
