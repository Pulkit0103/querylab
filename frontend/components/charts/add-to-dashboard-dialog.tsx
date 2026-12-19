"use client";

import { useState, type FormEvent } from "react";
import { useRouter } from "next/navigation";
import { Loader2 } from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { useAddWidget, useCreateDashboard, useDashboards } from "@/hooks/use-dashboards";
import type { ChartConfig } from "@/types/dashboards";

const NEW = "__new__";
const WIDTHS = [
  { value: 2, label: "Half width" },
  { value: 4, label: "Full width" },
  { value: 1, label: "Quarter width" },
];

function AddForm({
  chart,
  savedQueryId,
  defaultTitle,
  onDone,
}: {
  chart: ChartConfig;
  savedQueryId: string;
  defaultTitle: string;
  onDone: () => void;
}) {
  const router = useRouter();
  const dashboards = useDashboards();
  const create = useCreateDashboard();
  const add = useAddWidget();
  const list = dashboards.data ?? [];
  // Until the user picks, the most recently updated dashboard (or a new one).
  const [target, setTarget] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [title, setTitle] = useState(defaultTitle);
  const [width, setWidth] = useState(chart.kind === "number" ? 1 : 2);
  const chosen = target ?? list[0]?.id ?? NEW;
  const busy = create.isPending || add.isPending;
  const error = create.error ?? add.error;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    try {
      const dashboardId =
        chosen === NEW ? (await create.mutateAsync({ name: name.trim() || "My dashboard" })).id : chosen;
      await add.mutateAsync({
        dashboardId,
        body: { saved_query_id: savedQueryId, title: title.trim(), chart, width, height: chart.kind === "number" ? 1 : 2 },
      });
      toast.success("Chart added", {
        action: { label: "Open dashboard", onClick: () => router.push(`/dashboards/${dashboardId}`) },
      });
      onDone();
    } catch {
      // Shown below from the mutation's error.
    }
  };

  return (
    <form onSubmit={submit} className="space-y-4">
      <div className="space-y-1.5">
        <Label htmlFor="widget-dashboard">Dashboard</Label>
        <Select
          items={[{ value: NEW, label: "New dashboard…" }, ...list.map((d) => ({ value: d.id, label: d.name }))]}
          value={chosen}
          onValueChange={(v) => v && setTarget(String(v))}
        >
          <SelectTrigger id="widget-dashboard" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value={NEW}>New dashboard…</SelectItem>
            {list.map((d) => (
              <SelectItem key={d.id} value={d.id}>
                {d.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>
      {chosen === NEW && (
        <div className="space-y-1.5">
          <Label htmlFor="widget-new-dashboard">New dashboard name</Label>
          <Input
            id="widget-new-dashboard"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="My dashboard"
            maxLength={200}
          />
        </div>
      )}
      <div className="grid grid-cols-[1fr_9rem] gap-3">
        <div className="space-y-1.5">
          <Label htmlFor="widget-title">Chart title</Label>
          <Input id="widget-title" value={title} onChange={(e) => setTitle(e.target.value)} maxLength={200} autoFocus />
        </div>
        <div className="space-y-1.5">
          <Label htmlFor="widget-width">Size</Label>
          <Select items={WIDTHS} value={width} onValueChange={(v) => typeof v === "number" && setWidth(v)}>
            <SelectTrigger id="widget-width" className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {WIDTHS.map((w) => (
                <SelectItem key={w.value} value={w.value}>
                  {w.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      </div>
      {error && <p className="text-sm text-destructive">{error.message}</p>}
      <DialogFooter>
        <Button type="submit" disabled={busy || !title.trim()} className="gap-1.5 bg-brand text-brand-foreground hover:bg-brand/85">
          {busy && <Loader2 className="size-3.5 animate-spin" />} Add to dashboard
        </Button>
      </DialogFooter>
    </form>
  );
}

export function AddToDashboardDialog(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  chart: ChartConfig;
  savedQueryId: string;
  defaultTitle: string;
}) {
  return (
    <Dialog open={props.open} onOpenChange={props.onOpenChange}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>Add chart to a dashboard</DialogTitle>
          <DialogDescription>
            The dashboard re-runs the saved query, read-only, whenever it is opened or refreshed.
          </DialogDescription>
        </DialogHeader>
        {props.open && (
          <AddForm
            chart={props.chart}
            savedQueryId={props.savedQueryId}
            defaultTitle={props.defaultTitle}
            onDone={() => props.onOpenChange(false)}
          />
        )}
      </DialogContent>
    </Dialog>
  );
}
