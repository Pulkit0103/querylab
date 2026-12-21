-- Phase 17: AI SQL assistant.
--
-- The assistant is off in every workspace until an admin turns it on.
-- Sample values (row data) need a second switch, which the deployment can
-- forbid entirely. Usage is recorded per request for quotas and the admin
-- console; prompts and answers are never stored.

ALTER TABLE workspaces
    ADD COLUMN assistant_enabled boolean NOT NULL DEFAULT false,
    ADD COLUMN assistant_sample_values boolean NOT NULL DEFAULT false;

CREATE TABLE assistant_usage (
    id               uuid PRIMARY KEY,
    workspace_id     uuid NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    user_id          uuid REFERENCES users (id) ON DELETE SET NULL,
    demo             boolean NOT NULL DEFAULT false,
    action           text NOT NULL,
    provider         text NOT NULL,
    model            text NOT NULL,
    input_tokens     bigint NOT NULL DEFAULT 0,
    output_tokens    bigint NOT NULL DEFAULT 0,
    cached_tokens    bigint NOT NULL DEFAULT 0,
    thinking_tokens  bigint NOT NULL DEFAULT 0,
    outcome          text NOT NULL,
    created_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT assistant_usage_action CHECK (action IN ('explain', 'fix', 'ask', 'optimize')),
    CONSTRAINT assistant_usage_provider CHECK (provider IN ('gemini', 'anthropic')),
    CONSTRAINT assistant_usage_outcome CHECK (outcome IN ('answered', 'refused', 'invalid', 'failed')),
    CONSTRAINT assistant_usage_tokens CHECK (
        input_tokens >= 0 AND output_tokens >= 0 AND cached_tokens >= 0 AND thinking_tokens >= 0
    ),
    CONSTRAINT assistant_usage_model_length CHECK (char_length(model) <= 100)
);
CREATE INDEX assistant_usage_workspace_idx ON assistant_usage (workspace_id, created_at);
CREATE INDEX assistant_usage_demo_idx ON assistant_usage (created_at) WHERE demo;
