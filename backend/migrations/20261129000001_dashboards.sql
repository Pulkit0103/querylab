-- Phase 12: charts and dashboards.
--
-- A dashboard belongs to a workspace and holds widgets. Each widget charts
-- the result of a saved query of the same workspace; the query runs
-- read-only, as the viewer, whenever the dashboard is shown or refreshed.

CREATE TABLE dashboards (
    id               uuid PRIMARY KEY,
    workspace_id     uuid NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    created_by       uuid REFERENCES users (id) ON DELETE SET NULL,
    name             text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 200),
    description      text CHECK (description IS NULL OR char_length(description) <= 2000),
    -- Auto-refresh interval offered to viewers; NULL means manual refresh.
    refresh_seconds  integer CHECK (refresh_seconds IS NULL OR refresh_seconds BETWEEN 60 AND 86400),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX dashboards_workspace_idx ON dashboards (workspace_id, updated_at DESC);

CREATE TABLE dashboard_widgets (
    id              uuid PRIMARY KEY,
    dashboard_id    uuid NOT NULL REFERENCES dashboards (id) ON DELETE CASCADE,
    -- Deleting the saved query removes its widgets.
    saved_query_id  uuid NOT NULL REFERENCES saved_queries (id) ON DELETE CASCADE,
    title           text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 200),
    -- {kind, x, y[], stacked, horizontal}; validated by the API.
    chart           jsonb NOT NULL,
    position        integer NOT NULL DEFAULT 0,
    -- Grid units: 1–4 columns wide, 1–4 rows high.
    width           smallint NOT NULL DEFAULT 2 CHECK (width BETWEEN 1 AND 4),
    height          smallint NOT NULL DEFAULT 2 CHECK (height BETWEEN 1 AND 4),
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX dashboard_widgets_dashboard_idx ON dashboard_widgets (dashboard_id, position);
CREATE INDEX dashboard_widgets_query_idx ON dashboard_widgets (saved_query_id);
