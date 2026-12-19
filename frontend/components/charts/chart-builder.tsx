"use client";

import { AreaChart, BarChart3, Hash, LineChart, PieChart, Table2, type LucideIcon } from "lucide-react";

import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { CHART_KINDS, MAX_SERIES, isNumericColumn } from "@/lib/charts";
import { cn } from "@/lib/utils";
import type { ChartConfig, ChartKind } from "@/types/dashboards";
import type { CellValue, ColumnMeta } from "@/types/query";

const ICONS: Record<ChartKind, LucideIcon> = {
  bar: BarChart3,
  line: LineChart,
  area: AreaChart,
  pie: PieChart,
  number: Hash,
  table: Table2,
};

const NONE = "__none__";

function Chip({ pressed, onClick, children, disabled }: { pressed: boolean; onClick: () => void; children: React.ReactNode; disabled?: boolean }) {
  return (
    <button
      type="button"
      aria-pressed={pressed}
      disabled={disabled}
      onClick={onClick}
      className={cn(
        "rounded-md border px-2 py-0.5 text-xs transition-colors disabled:opacity-40",
        pressed ? "border-brand/50 bg-brand/15 text-foreground" : "text-muted-foreground hover:bg-accent",
      )}
    >
      {children}
    </button>
  );
}

/** Controls for a chart of a query result: kind, category and values. */
export function ChartBuilder({
  columns,
  rows,
  value,
  onChange,
}: {
  columns: ColumnMeta[];
  rows: CellValue[][];
  value: ChartConfig;
  onChange: (next: ChartConfig) => void;
}) {
  const numeric = columns.filter((_, i) => isNumericColumn(columns, rows, i)).map((c) => c.name);
  const needsX = value.kind !== "number" && value.kind !== "table";
  const singleY = value.kind === "pie" || value.kind === "number";
  const cartesian = value.kind === "bar" || value.kind === "line" || value.kind === "area";

  const setKind = (kind: ChartKind) => {
    const y = kind === "pie" || kind === "number" ? value.y.slice(0, 1) : value.y;
    const firstNumeric = numeric.find((n) => n !== value.x);
    onChange({ ...value, kind, y: y.length === 0 && kind !== "table" && firstNumeric ? [firstNumeric] : y });
  };
  const toggleY = (name: string) => {
    if (singleY) return onChange({ ...value, y: [name] });
    const has = value.y.includes(name);
    onChange({ ...value, y: has ? value.y.filter((y) => y !== name) : [...value.y, name].slice(0, MAX_SERIES) });
  };

  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-xs">
      <div role="radiogroup" aria-label="Chart type" className="flex items-center gap-0.5 rounded-md border p-0.5">
        {CHART_KINDS.map(({ kind, label }) => {
          const Icon = ICONS[kind];
          return (
            <button
              key={kind}
              type="button"
              role="radio"
              aria-checked={value.kind === kind}
              aria-label={label}
              title={label}
              onClick={() => setKind(kind)}
              className={cn(
                "flex size-7 items-center justify-center rounded",
                value.kind === kind ? "bg-brand/15 text-brand" : "text-muted-foreground hover:bg-accent",
              )}
            >
              <Icon className="size-3.5" />
            </button>
          );
        })}
      </div>

      {needsX && (
        <label className="flex items-center gap-2">
          <span className="text-muted-foreground">{value.kind === "pie" ? "Slices" : "X axis"}</span>
          <Select
            items={[{ value: NONE, label: "Choose…" }, ...columns.map((c) => ({ value: c.name, label: c.name }))]}
            value={value.x ?? NONE}
            onValueChange={(v) => onChange({ ...value, x: v === NONE || v === null ? null : String(v), y: value.y.filter((y) => y !== v) })}
          >
            <SelectTrigger size="sm" className="h-7 min-w-32 text-xs" aria-label="Category column">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {columns.map((c) => (
                <SelectItem key={c.name} value={c.name} className="text-xs">
                  {c.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </label>
      )}

      {value.kind !== "table" && (
        <div className="flex flex-wrap items-center gap-1.5" role="group" aria-label="Value columns">
          <span className="text-muted-foreground">{singleY ? "Value" : "Values"}</span>
          {numeric.length === 0 ? (
            <span className="text-muted-foreground">No numeric columns in this result.</span>
          ) : (
            numeric
              .filter((n) => n !== value.x)
              .map((n) => (
                <Chip
                  key={n}
                  pressed={value.y.includes(n)}
                  onClick={() => toggleY(n)}
                  disabled={!singleY && !value.y.includes(n) && value.y.length >= MAX_SERIES}
                >
                  {n}
                </Chip>
              ))
          )}
        </div>
      )}

      {cartesian && value.y.length > 1 && (
        <Chip pressed={!!value.stacked} onClick={() => onChange({ ...value, stacked: !value.stacked })}>
          Stacked
        </Chip>
      )}
      {value.kind === "bar" && (
        <Chip pressed={!!value.horizontal} onClick={() => onChange({ ...value, horizontal: !value.horizontal })}>
          Horizontal
        </Chip>
      )}
    </div>
  );
}
