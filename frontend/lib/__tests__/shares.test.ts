import { describe, expect, it } from "vitest";

import { shareStatus, type ShareLink } from "@/types/shares";

const link = (over: Partial<ShareLink>): ShareLink => ({
  id: "s",
  workspace_id: "w",
  created_by: null,
  created_by_name: null,
  kind: "query",
  saved_query_id: "q",
  dashboard_id: null,
  title: "t",
  include_sql: false,
  snapshot_at: "2026-01-01T00:00:00Z",
  expires_at: null,
  revoked_at: null,
  view_count: 0,
  last_viewed_at: null,
  created_at: "2026-01-01T00:00:00Z",
  ...over,
});

describe("shareStatus", () => {
  const now = new Date("2026-06-01T00:00:00Z");
  it("is active until revoked or expired", () => {
    expect(shareStatus(link({}), now)).toBe("active");
    expect(shareStatus(link({ expires_at: "2026-07-01T00:00:00Z" }), now)).toBe("active");
    expect(shareStatus(link({ expires_at: "2026-05-01T00:00:00Z" }), now)).toBe("expired");
    expect(shareStatus(link({ revoked_at: "2026-05-01T00:00:00Z", expires_at: "2026-05-01T00:00:00Z" }), now)).toBe("revoked");
  });
});
