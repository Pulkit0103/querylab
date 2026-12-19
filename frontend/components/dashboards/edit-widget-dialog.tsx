"use client";

import { useState, type FormEvent } from "react";
import { Loader2 } from "lucide-react";

import { ChartBuilder } from "@/components/charts/chart-builder";
import { ChartView } from "@/components/charts/chart-view";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useUpdateWidget } from "@/hooks/use-dashboards";
import { chartProblem } from "@/lib/charts";
import type { ChartConfig, Widget } from "@/types/dashboards";
import type { QueryResult } from "@/types/query";

function EditForm({
  dashboardId,
  widget,
  result,
  onDone,
}: {
  dashboardId: string;
  widget: Widget;
  result: QueryResult;
  onDone: () => void;
}) {
  const update = useUpdateWidget(dashboardId);
  const [title, setTitle] = useState(widget.title);
  const [chart, setChart] = useState<ChartConfig>(widget.chart);
  const problem = chartProblem(chart, result.columns);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    update.mutate({ id: widget.id, changes: { title: title.trim(), chart } }, { onSuccess: onDone });
  };

  return (
    <form onSubmit={submit} className="space-y-4">
      <div className="space-y-1.5">
        <Label htmlFor="edit-widget-title">Title</Label>
        <Input id="edit-widget-title" value={title} onChange={(e) => setTitle(e.target.value)} maxLength={200} />
      </div>
      <ChartBuilder columns={result.columns} rows={result.rows} value={chart} onChange={setChart} />
      <div className="h-64 rounded-md border p-2">
        <ChartView config={chart} columns={result.columns} rows={result.rows} />
      </div>
      {update.error && <p className="text-sm text-destructive">{update.error.message}</p>}
      <DialogFooter>
        <Button
          type="submit"
          disabled={update.isPending || !title.trim() || !!problem}
          className="gap-1.5 bg-brand text-brand-foreground hover:bg-brand/85"
        >
          {update.isPending && <Loader2 className="size-3.5 animate-spin" />} Save chart
        </Button>
      </DialogFooter>
    </form>
  );
}

export function EditWidgetDialog(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  dashboardId: string;
  widget: Widget;
  result: QueryResult;
}) {
  return (
    <Dialog open={props.open} onOpenChange={props.onOpenChange}>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>Edit chart</DialogTitle>
          <DialogDescription>Based on the latest result of “{props.widget.query_name}”.</DialogDescription>
        </DialogHeader>
        {props.open && (
          <EditForm
            dashboardId={props.dashboardId}
            widget={props.widget}
            result={props.result}
            onDone={() => props.onOpenChange(false)}
          />
        )}
      </DialogContent>
    </Dialog>
  );
}
