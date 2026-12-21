-- Phase 16: admin console.
--
-- Platform admins run the service: they see usage and can suspend accounts.
-- An operator grants the role directly in the database:
--   UPDATE users SET is_platform_admin = true WHERE lower(email) = '<email>';
-- A suspended account cannot sign in, and its sessions, API tokens and
-- schedules stop working until it is reinstated.

ALTER TABLE users
    ADD COLUMN is_platform_admin boolean NOT NULL DEFAULT false,
    ADD COLUMN suspended_at timestamptz,
    ADD COLUMN suspended_reason text CHECK (suspended_reason IS NULL OR char_length(suspended_reason) <= 500);

CREATE INDEX users_created_idx ON users (created_at DESC);
CREATE INDEX sessions_last_seen_idx ON sessions (last_seen_at);
CREATE INDEX query_history_executed_idx ON query_history (executed_at);
