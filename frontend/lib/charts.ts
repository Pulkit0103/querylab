import type { ChartConfig, ChartKind } from "@/types/dashboards";
import type { CellValue, ColumnMeta } from "@/types/query";

/** Series a chart may plot; more fold into small multiples or a table. */
export const MAX_SERIES = 8;
/** Pie slices before the rest are folded into "Other". */
export const MAX_SLICES = 7;

export const CHART_KINDS: { kind: ChartKind; label: string }[] = [
  { kind: "bar", label: "Bar" },
  { kind: "line", label: "Line" },
  { kind: "area", label: "Area" },
  { kind: "pie", label: "Pie" },
  { kind: "number", label: "Number" },
  { kind: "table", label: "Table" },
];

/** Categorical colors, in fixed order (see `--chart-N` in globals.css). */
export const SERIES_COLORS = Array.from({ length: MAX_SERIES }, (_, i) => `var(--chart-${i + 1})`);

const NUMERIC_TYPES = /^(int2|int4|int8|float4|float8|numeric|money|oid|smallint|integer|bigint|real|double precision|decimal)$/i;
const TEMPORAL_TYPES = /^(date|timestamp|timestamptz|timestamp with time zone|timestamp without time zone)$/i;

export function isTemporalType(type: string): boolean {
  return TEMPORAL_TYPES.test(type.trim());
}

/** A cell as a number, or null when it is not one (numeric arrives as text). */
export function toNumber(value: CellValue): number | null {
  if (typeof value === "number") return Number.isFinite(value) ? value : null;
  if (typeof value === "string" && value.trim() !== "" && /^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(value.trim())) {
    const n = Number(value);
    return Number.isFinite(n) ? n : null;
  }
  return null;
}

/** Numeric by type, or (for unknown types) when every non-null sample is. */
export function isNumericColumn(columns: ColumnMeta[], rows: CellValue[][], index: number): boolean {
  if (NUMERIC_TYPES.test(columns[index].type.trim())) return true;
  if (isTemporalType(columns[index].type)) return false;
  const sample = rows.slice(0, 50).map((r) => r[index]).filter((v) => v !== null);
  return sample.length > 0 && sample.every((v) => typeof v === "number");
}

/** A sensible first chart for a result. */
export function inferChart(columns: ColumnMeta[], rows: CellValue[][]): ChartConfig {
  if (columns.length === 0 || rows.length === 0) return { kind: "table", y: [] };
  const numeric = columns.map((_, i) => isNumericColumn(columns, rows, i));
  // A single row with a single value reads best as a number.
  if (rows.length === 1 && numeric.filter(Boolean).length === 1) {
    return { kind: "number", y: [columns[numeric.indexOf(true)].name] };
  }
  const xIndex = (() => {
    const temporal = columns.findIndex((c) => isTemporalType(c.type));
    if (temporal >= 0) return temporal;
    const text = numeric.indexOf(false);
    if (text >= 0) return text;
    return columns.length > 1 ? 0 : -1;
  })();
  const y = columns
    .filter((_, i) => i !== xIndex && numeric[i])
    .slice(0, MAX_SERIES)
    .map((c) => c.name);
  if (xIndex < 0 || y.length === 0) return { kind: "table", y: [] };
  const kind: ChartKind = isTemporalType(columns[xIndex].type) ? "line" : "bar";
  return { kind, x: columns[xIndex].name, y };
}

/** Why a chart cannot be drawn from these columns, or null when it can. */
export function chartProblem(config: ChartConfig, columns: ColumnMeta[]): string | null {
  const names = new Set(columns.map((c) => c.name));
  const missing = [config.x, ...config.y].filter((c): c is string => !!c && !names.has(c));
  if (missing.length > 0) return `The result has no column ${missing.map((m) => `“${m}”`).join(", ")}.`;
  switch (config.kind) {
    case "bar":
    case "line":
    case "area":
      if (!config.x) return "Choose a category column.";
      if (config.y.length === 0) return "Choose at least one value column.";
      if (config.y.length > MAX_SERIES) return `Choose at most ${MAX_SERIES} value columns.`;
      return null;
    case "pie":
      if (!config.x) return "Choose a category column.";
      return config.y.length === 1 ? null : "Choose one value column.";
    case "number":
      return config.y.length === 1 ? null : "Choose one value column.";
    case "table":
      return null;
  }
}

/** Short label for an x value: dates without their midnight time. */
export function formatCategory(value: CellValue, type: string): string {
  if (value === null || value === undefined) return "(empty)";
  if (typeof value === "string" && isTemporalType(type)) {
    const date = new Date(value);
    if (!Number.isNaN(date.getTime())) {
      const midnight = /T00:00(:00(\.0+)?)?(Z|[+-]00(:?00)?)?$/.test(value) || /^\d{4}-\d{2}-\d{2}$/.test(value);
      return midnight
        ? date.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric", timeZone: "UTC" })
        : date.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
    }
  }
  return typeof value === "object" ? JSON.stringify(value) : String(value);
}

export interface ChartSeries {
  /** Key in each data row (column names may contain characters Recharts treats as paths). */
  key: string;
  name: string;
  color: string;
}

export interface ChartData {
  rows: Record<string, string | number | null>[];
  series: ChartSeries[];
}

/** Rows keyed `x`, `s0`…`s7` for Recharts. */
export function chartData(config: ChartConfig, columns: ColumnMeta[], rows: CellValue[][]): ChartData {
  const index = new Map(columns.map((c, i) => [c.name, i]));
  const xi = config.x ? index.get(config.x) : undefined;
  const series = config.y.slice(0, MAX_SERIES).map((name, i) => ({ key: `s${i}`, name, color: SERIES_COLORS[i] }));
  const yi = config.y.slice(0, MAX_SERIES).map((name) => index.get(name));
  return {
    series,
    rows: rows.map((r) => {
      const row: Record<string, string | number | null> = {
        x: xi === undefined ? null : formatCategory(r[xi], columns[xi].type),
      };
      yi.forEach((i, s) => {
        row[`s${s}`] = i === undefined ? null : toNumber(r[i]);
      });
      return row;
    }),
  };
}

export interface Slice {
  name: string;
  value: number;
  color: string;
}

/** Pie slices, largest first; beyond `MAX_SLICES` they are summed as "Other". */
export function pieSlices(data: ChartData): Slice[] {
  const slices = data.rows
    .map((r) => ({ name: String(r.x ?? "(empty)"), value: typeof r.s0 === "number" ? r.s0 : 0 }))
    .filter((s) => s.value > 0)
    .sort((a, b) => b.value - a.value);
  const head = slices.slice(0, MAX_SLICES);
  const rest = slices.slice(MAX_SLICES).reduce((n, s) => n + s.value, 0);
  const all = rest > 0 ? [...head, { name: "Other", value: rest }] : head;
  return all.map((s, i) => ({ ...s, color: SERIES_COLORS[i % MAX_SERIES] }));
}

/** The value of a number chart: the first row's value column. */
export function headlineValue(config: ChartConfig, columns: ColumnMeta[], rows: CellValue[][]): CellValue {
  const i = columns.findIndex((c) => c.name === config.y[0]);
  return i < 0 || rows.length === 0 ? null : rows[0][i];
}
