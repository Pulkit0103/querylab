-- Phase 13a: read-only share links.
--
-- A share link publishes a snapshot of a saved query's result or of a
-- dashboard, captured (read-only, as the sharer) when the link is created or
-- refreshed. People with the link see the snapshot without an account and
-- never run anything on the database. Only a hash of the token is stored.

CREATE TABLE share_links (
    id              uuid PRIMARY KEY,
    token_hash      bytea NOT NULL UNIQUE,
    workspace_id    uuid NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    created_by      uuid REFERENCES users (id) ON DELETE SET NULL,
    kind            text NOT NULL CHECK (kind IN ('query', 'dashboard')),
    -- Deleting the shared query or dashboard removes its links.
    saved_query_id  uuid REFERENCES saved_queries (id) ON DELETE CASCADE,
    dashboard_id    uuid REFERENCES dashboards (id) ON DELETE CASCADE,
    title           text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 200),
    include_sql     boolean NOT NULL DEFAULT false,
    snapshot        jsonb NOT NULL,
    snapshot_at     timestamptz NOT NULL DEFAULT now(),
    expires_at      timestamptz,
    revoked_at      timestamptz,
    view_count      bigint NOT NULL DEFAULT 0,
    last_viewed_at  timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT share_links_target CHECK (
        (kind = 'query' AND saved_query_id IS NOT NULL AND dashboard_id IS NULL)
        OR (kind = 'dashboard' AND dashboard_id IS NOT NULL AND saved_query_id IS NULL)
    )
);
CREATE INDEX share_links_workspace_idx ON share_links (workspace_id, created_at DESC);
