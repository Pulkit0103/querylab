"use client";

import { useState } from "react";
import { useRouter } from "next/navigation";
import {
  ArrowLeft,
  ArrowRight,
  BarChart3,
  Loader2,
  MoreHorizontal,
  Pencil,
  RefreshCw,
  SquareTerminal,
  Table2,
  Trash2,
  XCircle,
} from "lucide-react";
import { toast } from "sonner";

import { ChartView } from "@/components/charts/chart-view";
import { EditWidgetDialog } from "@/components/dashboards/edit-widget-dialog";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { useDeleteWidget, useUpdateWidget, useWidgetResult } from "@/hooks/use-dashboards";
import { api, ApiError } from "@/lib/api-client";
import { formatDuration, formatNumber, formatRelativeTime } from "@/lib/format";
import { cn } from "@/lib/utils";
import { useEditorStore } from "@/stores/editor-store";
import type { Widget } from "@/types/dashboards";
import type { SavedQuery } from "@/types/library";

/** Grid columns a widget spans (static classes, for Tailwind). */
const SPAN = ["", "md:col-span-1", "md:col-span-2", "md:col-span-3", "md:col-span-4"];
/** Height of one grid row, px. */
export const ROW_HEIGHT = 150;
export const GAP = 16;

const WIDTHS = [
  { value: 1, label: "Quarter" },
  { value: 2, label: "Half" },
  { value: 3, label: "Three quarters" },
  { value: 4, label: "Full" },
];
const HEIGHTS = [
  { value: 1, label: "Short" },
  { value: 2, label: "Medium" },
  { value: 3, label: "Tall" },
  { value: 4, label: "Extra tall" },
];

export function WidgetCard({
  dashboardId,
  widget,
  canEdit,
  refetchInterval,
  isFirst,
  isLast,
  onMove,
}: {
  dashboardId: string;
  widget: Widget;
  canEdit: boolean;
  refetchInterval: number | false;
  isFirst: boolean;
  isLast: boolean;
  onMove: (direction: -1 | 1) => void;
}) {
  const router = useRouter();
  const openSavedQuery = useEditorStore((s) => s.openSavedQuery);
  const result = useWidgetResult(dashboardId, widget.id, refetchInterval);
  const update = useUpdateWidget(dashboardId);
  const remove = useDeleteWidget(dashboardId);
  const [showData, setShowData] = useState(false);
  const [editing, setEditing] = useState(false);

  const resize = (changes: { width?: number; height?: number }) =>
    update.mutate({ id: widget.id, changes }, { onError: (e) => toast.error(e.message) });

  const openInEditor = async () => {
    try {
      const q = await api.get<SavedQuery>(`/api/queries/${widget.saved_query_id}`);
      openSavedQuery({ id: q.id, name: q.name, sql: q.sql_content });
      router.push("/editor");
    } catch (e) {
      toast.error(e instanceof ApiError ? e.message : "Could not open the query");
    }
  };

  const data = result.data;
  return (
    <section
      aria-label={widget.title}
      className={cn("flex min-w-0 flex-col rounded-lg border bg-card", SPAN[widget.width])}
      style={{ height: widget.height * ROW_HEIGHT + (widget.height - 1) * GAP }}
    >
      <header className="flex shrink-0 items-center gap-2 px-4 pt-3 pb-1">
        <h3 className="min-w-0 flex-1 truncate text-sm font-medium" title={widget.title}>
          {widget.title}
        </h3>
        {result.isFetching && <Loader2 className="size-3.5 animate-spin text-muted-foreground" aria-label="Refreshing" />}
        <DropdownMenu>
          <DropdownMenuTrigger render={<Button size="icon-xs" variant="ghost" aria-label={`Actions for ${widget.title}`} />}>
            <MoreHorizontal className="size-3.5" />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-52">
            <DropdownMenuItem onClick={() => void result.refetch()}>
              <RefreshCw /> Refresh
            </DropdownMenuItem>
            {widget.chart.kind !== "table" && (
              <DropdownMenuItem onClick={() => setShowData((v) => !v)}>
                {showData ? <BarChart3 /> : <Table2 />} {showData ? "Show chart" : "Show data"}
              </DropdownMenuItem>
            )}
            <DropdownMenuItem onClick={openInEditor}>
              <SquareTerminal /> Open query in editor
            </DropdownMenuItem>
            {canEdit && (
              <>
                <DropdownMenuSeparator />
                <DropdownMenuItem onClick={() => setEditing(true)} disabled={!data}>
                  <Pencil /> Edit chart
                </DropdownMenuItem>
                <DropdownMenuSub>
                  <DropdownMenuSubTrigger>Width</DropdownMenuSubTrigger>
                  <DropdownMenuSubContent>
                    <DropdownMenuRadioGroup value={widget.width} onValueChange={(v) => resize({ width: Number(v) })}>
                      {WIDTHS.map((w) => (
                        <DropdownMenuRadioItem key={w.value} value={w.value}>
                          {w.label}
                        </DropdownMenuRadioItem>
                      ))}
                    </DropdownMenuRadioGroup>
                  </DropdownMenuSubContent>
                </DropdownMenuSub>
                <DropdownMenuSub>
                  <DropdownMenuSubTrigger>Height</DropdownMenuSubTrigger>
                  <DropdownMenuSubContent>
                    <DropdownMenuRadioGroup value={widget.height} onValueChange={(v) => resize({ height: Number(v) })}>
                      {HEIGHTS.map((h) => (
                        <DropdownMenuRadioItem key={h.value} value={h.value}>
                          {h.label}
                        </DropdownMenuRadioItem>
                      ))}
                    </DropdownMenuRadioGroup>
                  </DropdownMenuSubContent>
                </DropdownMenuSub>
                <DropdownMenuItem onClick={() => onMove(-1)} disabled={isFirst}>
                  <ArrowLeft /> Move earlier
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => onMove(1)} disabled={isLast}>
                  <ArrowRight /> Move later
                </DropdownMenuItem>
                <DropdownMenuSeparator />
                <DropdownMenuItem
                  variant="destructive"
                  onClick={() => remove.mutate(widget.id, { onError: (e) => toast.error(e.message) })}
                >
                  <Trash2 /> Remove from dashboard
                </DropdownMenuItem>
              </>
            )}
            <DropdownMenuSeparator />
            <DropdownMenuGroup>
              <DropdownMenuLabel className="truncate text-[11px] font-normal text-muted-foreground">
                Query: {widget.query_name}
              </DropdownMenuLabel>
            </DropdownMenuGroup>
          </DropdownMenuContent>
        </DropdownMenu>
      </header>

      <div className="min-h-0 flex-1 px-2 pb-1">
        {result.isPending ? (
          <Skeleton className="m-2 h-[calc(100%-1rem)]" />
        ) : result.error ? (
          <div role="alert" className="flex h-full flex-col items-center justify-center gap-2 p-4 text-center">
            <XCircle className="size-5 text-destructive" />
            <p className="max-w-sm text-xs text-destructive">{result.error.message}</p>
            <Button size="xs" variant="outline" onClick={() => void result.refetch()}>
              Try again
            </Button>
          </div>
        ) : data ? (
          <ChartView config={widget.chart} columns={data.columns} rows={data.rows} showData={showData} />
        ) : null}
      </div>

      <footer className="flex shrink-0 items-center gap-2 px-4 pb-2 text-[11px] text-muted-foreground">
        {data && (
          <>
            <span className="tabular-nums">{formatNumber(data.row_count)} rows</span>
            <span aria-hidden>·</span>
            <span className="tabular-nums">{formatDuration(data.execution_time_ms)}</span>
            {data.truncated && <span className="text-warning">· first {formatNumber(data.row_count)} rows</span>}
            <span className="ml-auto">updated {formatRelativeTime(new Date(result.dataUpdatedAt).toISOString())}</span>
          </>
        )}
      </footer>

      {canEdit && data && (
        <EditWidgetDialog
          open={editing}
          onOpenChange={setEditing}
          dashboardId={dashboardId}
          widget={widget}
          result={data}
        />
      )}
    </section>
  );
}
