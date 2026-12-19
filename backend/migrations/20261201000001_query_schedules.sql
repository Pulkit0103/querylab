-- Phase 13b: scheduled queries.
--
-- A schedule runs a saved query of its workspace hourly, daily or weekly
-- (UTC), read-only and as the member who created it, and sends the result to
-- Slack or a webhook — always, or only when an alert condition matches.
-- Destination URLs often embed a secret, so they are encrypted like
-- connection credentials. Instances claim due schedules with
-- FOR UPDATE SKIP LOCKED, so each run happens once.

CREATE TABLE query_schedules (
    id                     uuid PRIMARY KEY,
    workspace_id           uuid NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    saved_query_id         uuid NOT NULL REFERENCES saved_queries (id) ON DELETE CASCADE,
    -- Runs as this member; the schedule goes when they do.
    created_by             uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name                   text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 200),
    frequency              text NOT NULL CHECK (frequency IN ('hourly', 'daily', 'weekly')),
    minute                 smallint NOT NULL DEFAULT 0 CHECK (minute BETWEEN 0 AND 59),
    hour                   smallint NOT NULL DEFAULT 9 CHECK (hour BETWEEN 0 AND 23),
    -- 0 = Monday … 6 = Sunday (weekly only).
    weekday                smallint NOT NULL DEFAULT 0 CHECK (weekday BETWEEN 0 AND 6),
    condition              text NOT NULL DEFAULT 'always'
        CHECK (condition IN ('always', 'rows', 'no_rows', 'value_above', 'value_below')),
    threshold              double precision,
    destination            text NOT NULL CHECK (destination IN ('slack', 'webhook')),
    destination_encrypted  bytea NOT NULL,
    -- Shown to members instead of the URL.
    destination_host       text NOT NULL,
    enabled                boolean NOT NULL DEFAULT true,
    next_run_at            timestamptz NOT NULL,
    last_run_at            timestamptz,
    last_status            text,
    consecutive_failures   integer NOT NULL DEFAULT 0,
    created_at             timestamptz NOT NULL DEFAULT now(),
    updated_at             timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT query_schedules_threshold CHECK (
        condition NOT IN ('value_above', 'value_below') OR threshold IS NOT NULL
    )
);
CREATE INDEX query_schedules_due_idx ON query_schedules (next_run_at) WHERE enabled;
CREATE INDEX query_schedules_workspace_idx ON query_schedules (workspace_id, created_at DESC);

CREATE TABLE schedule_runs (
    id           uuid PRIMARY KEY,
    schedule_id  uuid NOT NULL REFERENCES query_schedules (id) ON DELETE CASCADE,
    started_at   timestamptz NOT NULL DEFAULT now(),
    finished_at  timestamptz,
    -- delivered: sent; skipped: the condition did not match; failed: query or delivery failed.
    status       text NOT NULL CHECK (status IN ('delivered', 'skipped', 'failed')),
    manual       boolean NOT NULL DEFAULT false,
    row_count    integer,
    duration_ms  integer,
    error        text
);
CREATE INDEX schedule_runs_schedule_idx ON schedule_runs (schedule_id, started_at DESC);
