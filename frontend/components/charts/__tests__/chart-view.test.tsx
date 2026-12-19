// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { ChartView } from "@/components/charts/chart-view";
import type { ColumnMeta } from "@/types/query";

afterEach(cleanup);

const columns: ColumnMeta[] = [
  { name: "status", type: "TEXT" },
  { name: "orders", type: "INT8" },
];
const rows = [
  ["paid", 1200],
  ["shipped", "980"],
];

describe("ChartView", () => {
  it("shows a headline number", () => {
    render(<ChartView config={{ kind: "number", y: ["orders"] }} columns={columns} rows={rows} />);
    expect(screen.getByText("1,200")).toBeTruthy();
    expect(screen.getByText("orders")).toBeTruthy();
  });

  it("shows the data table for table charts and on request", () => {
    const { rerender } = render(<ChartView config={{ kind: "table", y: [] }} columns={columns} rows={rows} />);
    expect(screen.getByRole("table")).toBeTruthy();
    expect(screen.getByText("shipped")).toBeTruthy();
    rerender(<ChartView config={{ kind: "bar", x: "status", y: ["orders"] }} columns={columns} rows={rows} showData />);
    expect(screen.getAllByRole("row")).toHaveLength(3);
  });

  it("explains a chart that no longer fits the result", () => {
    render(<ChartView config={{ kind: "line", x: "month", y: ["orders"] }} columns={columns} rows={rows} />);
    expect(screen.getByText("The result has no column “month”.")).toBeTruthy();
  });

  it("says when there are no rows", () => {
    render(<ChartView config={{ kind: "bar", x: "status", y: ["orders"] }} columns={columns} rows={[]} />);
    expect(screen.getByText("No rows.")).toBeTruthy();
  });
});
