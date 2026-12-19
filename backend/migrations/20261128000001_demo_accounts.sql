-- Phase 11: shared demo accounts.
--
-- A demo account is a normal user that anyone may sign in to (with its known
-- password, or one click from the landing page). The API restricts it to
-- reading, querying and saving examples; account, connection and workspace
-- management are refused, and its saved items and history reset daily.
--
-- An operator turns an account into a demo account directly in the database:
--   UPDATE users SET is_demo = true WHERE lower(email) = 'demo@querylab.dev';

ALTER TABLE users ADD COLUMN is_demo boolean NOT NULL DEFAULT false;

CREATE INDEX users_demo_idx ON users (created_at) WHERE is_demo;
