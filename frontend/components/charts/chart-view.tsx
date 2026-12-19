"use client";

import {
  Area,
  AreaChart,
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  Legend,
  Line,
  LineChart,
  Pie,
  PieChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
  type TooltipContentProps,
} from "recharts";

import { chartData, chartProblem, formatCategory, headlineValue, pieSlices, toNumber, type ChartSeries } from "@/lib/charts";
import { formatNumber } from "@/lib/format";
import type { ChartConfig } from "@/types/dashboards";
import type { CellValue, ColumnMeta } from "@/types/query";

const AXIS = { fontSize: 11, fill: "var(--muted-foreground)" };
const MARGIN = { top: 8, right: 12, left: 4, bottom: 0 };

const compact = (n: number) =>
  Math.abs(n) >= 10_000 ? new Intl.NumberFormat(undefined, { notation: "compact", maximumFractionDigits: 1 }).format(n) : formatNumber(n);

function SeriesTooltip({ active, payload, label }: TooltipContentProps<number, string>) {
  if (!active || !payload?.length) return null;
  return (
    <div className="rounded-md border bg-popover px-3 py-2 text-xs shadow-md">
      {label !== undefined && <p className="mb-1 font-medium text-foreground">{String(label)}</p>}
      {payload.map((p) => (
        <p key={String(p.dataKey ?? p.name)} className="flex items-center gap-2 text-muted-foreground">
          <span className="size-2 shrink-0 rounded-sm" style={{ background: p.color ?? p.payload?.color }} />
          {p.name}
          <span className="ml-auto pl-4 text-foreground tabular-nums">
            {p.value === null || p.value === undefined ? "—" : formatNumber(Number(p.value))}
          </span>
        </p>
      ))}
    </div>
  );
}

function SeriesLegend({ series }: { series: { name: string; color: string }[] }) {
  return (
    <ul className="flex flex-wrap justify-end gap-x-3 gap-y-1 px-1 pb-1 text-xs text-muted-foreground">
      {series.map((s) => (
        <li key={s.name} className="flex items-center gap-1.5">
          <span aria-hidden className="size-2 rounded-sm" style={{ background: s.color }} />
          {s.name}
        </li>
      ))}
    </ul>
  );
}

function legendFor(series: ChartSeries[]) {
  // One series needs no legend: the title names it.
  return series.length > 1 ? (
    <Legend verticalAlign="top" align="right" content={() => <SeriesLegend series={series} />} />
  ) : null;
}

function DataTable({ columns, rows, limit = 200 }: { columns: ColumnMeta[]; rows: CellValue[][]; limit?: number }) {
  return (
    <div className="h-full overflow-auto">
      <table className="w-full text-xs">
        <thead className="sticky top-0 bg-card">
          <tr>
            {columns.map((c) => (
              <th key={c.name} className="border-b px-2 py-1.5 text-left font-medium text-muted-foreground">
                {c.name}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.slice(0, limit).map((r, i) => (
            <tr key={i} className="border-b last:border-0">
              {r.map((v, j) => {
                const n = toNumber(v);
                return (
                  <td key={j} className={n !== null ? "px-2 py-1 text-right tabular-nums" : "px-2 py-1"}>
                    {v === null ? <span className="text-muted-foreground">null</span> : formatCategory(v, columns[j].type)}
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
      {rows.length > limit && (
        <p className="px-2 py-1.5 text-[11px] text-muted-foreground">
          Showing {formatNumber(limit)} of {formatNumber(rows.length)} rows.
        </p>
      )}
    </div>
  );
}

/**
 * Draws a query result as configured. Fills its parent: give the parent a
 * height. `showData` swaps the chart for its data table (the accessible
 * view of any chart).
 */
export function ChartView({
  config,
  columns,
  rows,
  showData = false,
}: {
  config: ChartConfig;
  columns: ColumnMeta[];
  rows: CellValue[][];
  showData?: boolean;
}) {
  const problem = chartProblem(config, columns);
  if (problem) {
    return <p className="flex h-full items-center justify-center p-4 text-center text-xs text-muted-foreground">{problem}</p>;
  }
  if (showData || config.kind === "table") return <DataTable columns={columns} rows={rows} />;
  if (rows.length === 0) {
    return <p className="flex h-full items-center justify-center text-xs text-muted-foreground">No rows.</p>;
  }

  if (config.kind === "number") {
    const value = headlineValue(config, columns, rows);
    const n = toNumber(value);
    return (
      <div className="flex h-full flex-col items-center justify-center gap-1 p-2">
        <p className="text-4xl font-semibold tracking-tight tabular-nums">
          {n !== null ? formatNumber(n) : value === null ? "—" : String(value)}
        </p>
        <p className="text-xs text-muted-foreground">{config.y[0]}</p>
      </div>
    );
  }

  const data = chartData(config, columns, rows);

  if (config.kind === "pie") {
    const slices = pieSlices(data);
    const total = slices.reduce((n, s) => n + s.value, 0);
    return (
      <div className="flex h-full min-h-0 flex-col">
        <SeriesLegend series={slices} />
        <div className="min-h-0 flex-1">
          <ResponsiveContainer width="100%" height="100%">
            <PieChart>
              <Tooltip content={(p) => <SeriesTooltip {...(p as TooltipContentProps<number, string>)} label={undefined} />} />
              <Pie
                data={slices}
                dataKey="value"
                nameKey="name"
                innerRadius="55%"
                outerRadius="85%"
                stroke="var(--card)"
                strokeWidth={2}
                isAnimationActive={false}
              >
                {slices.map((s) => (
                  <Cell key={s.name} fill={s.color} />
                ))}
              </Pie>
              <text x="50%" y="50%" textAnchor="middle" dominantBaseline="middle" className="fill-foreground text-sm font-semibold">
                {compact(total)}
              </text>
            </PieChart>
          </ResponsiveContainer>
        </div>
      </div>
    );
  }

  const tooltip = (
    <Tooltip
      cursor={config.kind === "bar" ? { fill: "var(--accent)", opacity: 0.5 } : { stroke: "var(--border)" }}
      content={(p) => <SeriesTooltip {...(p as TooltipContentProps<number, string>)} />}
    />
  );
  const grid = <CartesianGrid vertical={false} stroke="var(--border)" strokeOpacity={0.6} />;
  const valueAxis = { tick: AXIS, axisLine: false, tickLine: false, tickFormatter: compact, width: 48 } as const;
  const categoryAxis = { dataKey: "x", tick: AXIS, axisLine: false, tickLine: false, minTickGap: 12 } as const;
  const stack = config.stacked ? "stack" : undefined;

  if (config.kind === "bar") {
    const horizontal = !!config.horizontal;
    return (
      <ResponsiveContainer width="100%" height="100%">
        <BarChart data={data.rows} layout={horizontal ? "vertical" : "horizontal"} margin={MARGIN} barCategoryGap="20%">
          {horizontal ? <CartesianGrid horizontal={false} stroke="var(--border)" strokeOpacity={0.6} /> : grid}
          {horizontal ? (
            <>
              <XAxis type="number" {...valueAxis} />
              <YAxis type="category" {...categoryAxis} width={96} />
            </>
          ) : (
            <>
              <XAxis {...categoryAxis} />
              <YAxis {...valueAxis} />
            </>
          )}
          {tooltip}
          {legendFor(data.series)}
          {data.series.map((s, i) => (
            <Bar
              key={s.key}
              dataKey={s.key}
              name={s.name}
              fill={s.color}
              stackId={stack}
              stroke="var(--card)"
              strokeWidth={stack ? 2 : 0}
              radius={!stack || i === data.series.length - 1 ? (horizontal ? [0, 4, 4, 0] : [4, 4, 0, 0]) : 0}
              isAnimationActive={false}
            />
          ))}
        </BarChart>
      </ResponsiveContainer>
    );
  }

  if (config.kind === "area") {
    return (
      <ResponsiveContainer width="100%" height="100%">
        <AreaChart data={data.rows} margin={MARGIN}>
          {grid}
          <XAxis {...categoryAxis} />
          <YAxis {...valueAxis} />
          {tooltip}
          {legendFor(data.series)}
          {data.series.map((s) => (
            <Area
              key={s.key}
              type="monotone"
              dataKey={s.key}
              name={s.name}
              stroke={s.color}
              strokeWidth={2}
              fill={s.color}
              fillOpacity={config.stacked ? 0.7 : 0.18}
              stackId={stack}
              dot={false}
              activeDot={{ r: 4, stroke: "var(--card)", strokeWidth: 2 }}
              connectNulls
              isAnimationActive={false}
            />
          ))}
        </AreaChart>
      </ResponsiveContainer>
    );
  }

  return (
    <ResponsiveContainer width="100%" height="100%">
      <LineChart data={data.rows} margin={MARGIN}>
        {grid}
        <XAxis {...categoryAxis} />
        <YAxis {...valueAxis} />
        {tooltip}
        {legendFor(data.series)}
        {data.series.map((s) => (
          <Line
            key={s.key}
            type="monotone"
            dataKey={s.key}
            name={s.name}
            stroke={s.color}
            strokeWidth={2}
            dot={data.rows.length <= 40 ? { r: 3, strokeWidth: 0, fill: s.color } : false}
            activeDot={{ r: 4, stroke: "var(--card)", strokeWidth: 2 }}
            connectNulls
            isAnimationActive={false}
          />
        ))}
      </LineChart>
    </ResponsiveContainer>
  );
}
