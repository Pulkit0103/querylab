"use client";

import { useState } from "react";
import { LayoutDashboard } from "lucide-react";

import { EmptyState } from "@/components/common/empty-state";
import { AddToDashboardDialog } from "@/components/charts/add-to-dashboard-dialog";
import { ChartBuilder } from "@/components/charts/chart-builder";
import { ChartView } from "@/components/charts/chart-view";
import { Button } from "@/components/ui/button";
import { chartProblem, inferChart } from "@/lib/charts";
import { useEditorStore } from "@/stores/editor-store";
import type { ChartConfig } from "@/types/dashboards";
import type { QueryResult } from "@/types/query";

/**
 * Charts the result of the active tab. The chart follows each new result
 * while it still fits its columns; otherwise a new one is suggested.
 */
export function ChartTab({ tabId, result }: { tabId: string; result: QueryResult | null }) {
  const tab = useEditorStore((s) => s.tabs.find((t) => t.id === tabId));
  const [custom, setCustom] = useState<ChartConfig | null>(null);
  const [adding, setAdding] = useState(false);

  if (!result || result.columns.length === 0) {
    return (
      <EmptyState
        icon={LayoutDashboard}
        title="Nothing to chart yet"
        description="Run a query that returns rows, then pick how to draw them."
      />
    );
  }
  const { columns, rows } = result;
  const config = custom && !chartProblem(custom, columns) ? custom : inferChart(columns, rows);
  const savedQueryId = tab?.savedQueryId ?? null;
  const dirty = !!tab && tab.savedQueryId !== null && tab.savedSql !== tab.sql;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex shrink-0 flex-wrap items-center gap-3 border-b px-3 py-2">
        <ChartBuilder columns={columns} rows={rows} value={config} onChange={setCustom} />
        <div className="ml-auto flex items-center gap-2">
          {!savedQueryId && <span className="text-xs text-muted-foreground">Save the query (Ctrl + S) to add it to a dashboard.</span>}
          {dirty && <span className="text-xs text-warning">Save your changes first: dashboards run the saved SQL.</span>}
          <Button
            size="xs"
            variant="outline"
            className="gap-1"
            disabled={!savedQueryId || !!chartProblem(config, columns)}
            onClick={() => setAdding(true)}
          >
            <LayoutDashboard className="size-3" /> Add to dashboard
          </Button>
        </div>
      </div>
      <div className="min-h-0 flex-1 p-3">
        <ChartView config={config} columns={columns} rows={rows} />
      </div>
      {savedQueryId && (
        <AddToDashboardDialog
          open={adding}
          onOpenChange={setAdding}
          chart={config}
          savedQueryId={savedQueryId}
          defaultTitle={tab?.title ?? "Chart"}
        />
      )}
    </div>
  );
}
