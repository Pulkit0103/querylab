export type Frequency = "hourly" | "daily" | "weekly";
export type Condition = "always" | "rows" | "no_rows" | "value_above" | "value_below";
export type Destination = "slack" | "webhook";
export type RunStatus = "delivered" | "skipped" | "failed";

export interface Schedule {
  id: string;
  workspace_id: string;
  saved_query_id: string;
  query_name: string;
  created_by: string;
  created_by_name: string | null;
  name: string;
  frequency: Frequency;
  minute: number;
  hour: number;
  /** 0 = Monday … 6 = Sunday. */
  weekday: number;
  condition: Condition;
  threshold: number | null;
  destination: Destination;
  /** The destination URL itself is never returned. */
  destination_host: string;
  enabled: boolean;
  next_run_at: string;
  last_run_at: string | null;
  last_status: RunStatus | null;
  consecutive_failures: number;
  created_at: string;
  updated_at: string;
}

export interface ScheduleRun {
  id: string;
  schedule_id: string;
  started_at: string;
  finished_at: string | null;
  status: RunStatus;
  manual: boolean;
  row_count: number | null;
  duration_ms: number | null;
  error: string | null;
}

export interface ScheduleInput {
  saved_query_id: string;
  name: string;
  frequency: Frequency;
  minute: number;
  hour: number;
  weekday: number;
  condition: Condition;
  threshold: number | null;
  destination: Destination;
  /** Required when creating; omit to keep the current one when editing. */
  destination_url?: string;
  enabled: boolean;
}
