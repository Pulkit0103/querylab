export type ChartKind = "bar" | "line" | "area" | "pie" | "number" | "table";

/** How a query result is drawn; column names refer to the result. */
export interface ChartConfig {
  kind: ChartKind;
  /** Category or time column (bar, line, area, pie). */
  x?: string | null;
  /** Value columns (at most 8). */
  y: string[];
  stacked?: boolean;
  horizontal?: boolean;
}

export interface Dashboard {
  id: string;
  workspace_id: string;
  created_by: string | null;
  name: string;
  description: string | null;
  refresh_seconds: number | null;
  widget_count: number;
  created_at: string;
  updated_at: string;
}

export interface Widget {
  id: string;
  dashboard_id: string;
  saved_query_id: string;
  title: string;
  chart: ChartConfig;
  position: number;
  /** Grid columns, 1–4. */
  width: number;
  /** Grid rows, 1–4. */
  height: number;
  query_name: string;
  connection_id: string | null;
  created_at: string;
  updated_at: string;
}

export interface DashboardDetail extends Dashboard {
  widgets: Widget[];
  can_edit: boolean;
}

export interface DashboardInput {
  name: string;
  description?: string | null;
  refresh_seconds?: number | null;
}

export interface WidgetInput {
  saved_query_id: string;
  title: string;
  chart: ChartConfig;
  width?: number;
  height?: number;
}
