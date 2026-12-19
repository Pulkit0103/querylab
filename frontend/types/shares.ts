import type { ChartConfig } from "@/types/dashboards";
import type { CellValue, ColumnMeta } from "@/types/query";

export type ShareKind = "query" | "dashboard";

export interface ShareLink {
  id: string;
  workspace_id: string;
  created_by: string | null;
  created_by_name: string | null;
  kind: ShareKind;
  saved_query_id: string | null;
  dashboard_id: string | null;
  title: string;
  include_sql: boolean;
  snapshot_at: string;
  expires_at: string | null;
  revoked_at: string | null;
  view_count: number;
  last_viewed_at: string | null;
  created_at: string;
}

/** Returned once, at creation: the only time the link is shown. */
export interface CreatedShare extends ShareLink {
  token: string;
  url: string;
}

export interface CreateShareInput {
  kind: ShareKind;
  target_id: string;
  title?: string;
  include_sql?: boolean;
  expires_in_days?: number | null;
}

export interface ResultSnapshot {
  columns: ColumnMeta[];
  rows: CellValue[][];
  row_count: number;
  truncated: boolean;
  execution_time_ms: number;
}

export interface WidgetSnapshot {
  title: string;
  chart: ChartConfig;
  width: number;
  height: number;
  result?: ResultSnapshot;
  error?: string;
  sql?: string;
}

export type Snapshot =
  | { kind: "query"; description: string | null; sql?: string; result: ResultSnapshot }
  | { kind: "dashboard"; description: string | null; widgets: WidgetSnapshot[] };

export interface PublicShare {
  title: string;
  snapshot: Snapshot;
  snapshot_at: string;
  expires_at: string | null;
}

/** Whether a link still works. */
export function shareStatus(link: ShareLink, now = new Date()): "active" | "revoked" | "expired" {
  if (link.revoked_at) return "revoked";
  if (link.expires_at && new Date(link.expires_at) <= now) return "expired";
  return "active";
}
