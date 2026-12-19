import { describe, expect, it } from "vitest";

import { chartData, chartProblem, formatCategory, headlineValue, inferChart, pieSlices, toNumber } from "@/lib/charts";
import type { ColumnMeta } from "@/types/query";

const col = (name: string, type: string): ColumnMeta => ({ name, type });

describe("toNumber", () => {
  it("reads numbers and numeric text, nothing else", () => {
    expect(toNumber(42)).toBe(42);
    expect(toNumber("12345.67")).toBe(12345.67);
    expect(toNumber("-3e2")).toBe(-300);
    expect(toNumber("NaN")).toBeNull();
    expect(toNumber("12 apples")).toBeNull();
    expect(toNumber("")).toBeNull();
    expect(toNumber(null)).toBeNull();
    expect(toNumber(true)).toBeNull();
  });
});

describe("inferChart", () => {
  it("draws a time series as a line", () => {
    const columns = [col("month", "DATE"), col("orders", "INT8"), col("revenue", "NUMERIC")];
    expect(inferChart(columns, [["2024-01-01", 3, "10.5"]])).toEqual({ kind: "line", x: "month", y: ["orders", "revenue"] });
  });

  it("draws categories as bars and single values as a number", () => {
    const columns = [col("status", "TEXT"), col("n", "INT4")];
    expect(inferChart(columns, [["paid", 1], ["shipped", 2]])).toEqual({ kind: "bar", x: "status", y: ["n"] });
    expect(inferChart([col("total", "NUMERIC")], [["99.5"]])).toEqual({ kind: "number", y: ["total"] });
  });

  it("falls back to a table when there is nothing to plot", () => {
    expect(inferChart([col("name", "TEXT")], [["a"]])).toEqual({ kind: "table", y: [] });
    expect(inferChart([], [])).toEqual({ kind: "table", y: [] });
  });

  it("detects numbers in columns of unknown type from their values", () => {
    const columns = [col("label", "UNKNOWN"), col("value", "UNKNOWN")];
    expect(inferChart(columns, [["a", 1], ["b", 2]]).y).toEqual(["value"]);
  });

  it("caps the number of series", () => {
    const columns = [col("x", "TEXT"), ...Array.from({ length: 10 }, (_, i) => col(`v${i}`, "INT4"))];
    expect(inferChart(columns, [["a", ...Array(10).fill(1)], ["b", ...Array(10).fill(2)]]).y).toHaveLength(8);
  });
});

describe("chartProblem", () => {
  const columns = [col("status", "TEXT"), col("n", "INT4")];
  it("accepts valid charts", () => {
    expect(chartProblem({ kind: "bar", x: "status", y: ["n"] }, columns)).toBeNull();
    expect(chartProblem({ kind: "table", y: [] }, columns)).toBeNull();
  });
  it("names missing columns and requirements", () => {
    expect(chartProblem({ kind: "bar", x: "month", y: ["n"] }, columns)).toContain("“month”");
    expect(chartProblem({ kind: "line", x: "status", y: [] }, columns)).toBe("Choose at least one value column.");
    expect(chartProblem({ kind: "pie", x: null, y: ["n"] }, columns)).toBe("Choose a category column.");
    expect(chartProblem({ kind: "number", y: [] }, columns)).toBe("Choose one value column.");
  });
});

describe("chart data", () => {
  it("keys series by position and converts numeric text", () => {
    const columns = [col("day", "DATE"), col("a.b", "NUMERIC")];
    const data = chartData({ kind: "line", x: "day", y: ["a.b"] }, columns, [["2024-03-01", "1.5"], ["2024-03-02", null]]);
    expect(data.series).toEqual([{ key: "s0", name: "a.b", color: "var(--chart-1)" }]);
    expect(data.rows[0].s0).toBe(1.5);
    expect(data.rows[1].s0).toBeNull();
    expect(data.rows[0].x).toMatch(/2024/);
  });

  it("folds small pie slices into Other, largest first", () => {
    const columns = [col("k", "TEXT"), col("v", "INT4")];
    const rows = Array.from({ length: 10 }, (_, i) => [`k${i}`, i + 1]);
    const slices = pieSlices(chartData({ kind: "pie", x: "k", y: ["v"] }, columns, rows));
    expect(slices).toHaveLength(8);
    expect(slices[0]).toMatchObject({ name: "k9", value: 10 });
    expect(slices[7]).toMatchObject({ name: "Other", value: 1 + 2 + 3 });
  });

  it("reads the headline value from the first row", () => {
    const columns = [col("n", "INT8")];
    expect(headlineValue({ kind: "number", y: ["n"] }, columns, [[7], [8]])).toBe(7);
    expect(headlineValue({ kind: "number", y: ["n"] }, columns, [])).toBeNull();
  });

  it("formats dates without a midnight time", () => {
    expect(formatCategory("2024-05-01T00:00:00Z", "TIMESTAMPTZ")).not.toContain(":");
    expect(formatCategory(null, "TEXT")).toBe("(empty)");
    expect(formatCategory({ a: 1 }, "JSONB")).toBe('{"a":1}');
  });
});
