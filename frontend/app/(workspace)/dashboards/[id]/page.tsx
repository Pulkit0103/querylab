"use client";

import { useState } from "react";
import Link from "next/link";
import { useParams, useRouter } from "next/navigation";
import { useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, LayoutDashboard, RefreshCw, Settings2, Share2, Trash2 } from "lucide-react";
import { toast } from "sonner";

import { EmptyState } from "@/components/common/empty-state";
import { PageContainer } from "@/components/common/page-container";
import { DashboardSettingsDialog, REFRESH_OPTIONS } from "@/components/dashboards/dashboard-settings-dialog";
import { WidgetCard } from "@/components/dashboards/widget-card";
import { ShareDialog } from "@/components/shares/share-dialog";
import { useMe } from "@/hooks/use-auth";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button, buttonVariants } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import {
  dashboardKeys,
  useDashboard,
  useDeleteDashboard,
  useReorderWidgets,
  useUpdateDashboard,
} from "@/hooks/use-dashboards";
import { cn } from "@/lib/utils";

export default function DashboardPage() {
  const { id } = useParams<{ id: string }>();
  const router = useRouter();
  const qc = useQueryClient();
  const dashboard = useDashboard(id);
  const update = useUpdateDashboard(id);
  const remove = useDeleteDashboard();
  const reorder = useReorderWidgets(id);
  const [editing, setEditing] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [sharing, setSharing] = useState(false);
  const { data: me } = useMe();
  // Each viewer may choose their own refresh; the dashboard's is the default.
  const [refresh, setRefresh] = useState<number | null>(null);

  if (dashboard.isPending) {
    return (
      <PageContainer title="Dashboard">
        <div className="grid gap-4 md:grid-cols-4">
          <Skeleton className="h-72 md:col-span-4" />
          <Skeleton className="h-72 md:col-span-2" />
          <Skeleton className="h-72 md:col-span-2" />
        </div>
      </PageContainer>
    );
  }
  if (dashboard.error) {
    return (
      <PageContainer title="Dashboard">
        <EmptyState
          icon={LayoutDashboard}
          title={dashboard.error.status === 404 ? "Dashboard not found" : "Could not load the dashboard"}
          description={dashboard.error.status === 404 ? "It was deleted, or it belongs to another workspace." : dashboard.error.message}
          action={
            <Link href="/dashboards" className={cn(buttonVariants({ size: "sm", variant: "outline" }), "")}>
              All dashboards
            </Link>
          }
        />
      </PageContainer>
    );
  }

  const d = dashboard.data;
  const seconds = refresh ?? d.refresh_seconds ?? 0;
  const refetchInterval = seconds > 0 ? seconds * 1000 : false;
  const move = (index: number, direction: -1 | 1) => {
    const ids = d.widgets.map((w) => w.id);
    const target = index + direction;
    if (target < 0 || target >= ids.length) return;
    [ids[index], ids[target]] = [ids[target], ids[index]];
    reorder.mutate(ids, { onError: (e) => toast.error(e.message) });
  };

  return (
    <PageContainer
      title={d.name}
      description={d.description ?? undefined}
      className="max-w-7xl"
      actions={
        <>
          <Link href="/dashboards" className={cn(buttonVariants({ size: "sm", variant: "ghost" }), "gap-1.5")}>
            <ArrowLeft className="size-3.5" /> All dashboards
          </Link>
          <Select items={REFRESH_OPTIONS} value={seconds} onValueChange={(v) => typeof v === "number" && setRefresh(v)}>
            <SelectTrigger size="sm" className="w-40" aria-label="Auto-refresh">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {REFRESH_OPTIONS.map((o) => (
                <SelectItem key={o.value} value={o.value}>
                  {o.value === 0 ? "Auto-refresh off" : o.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <Button
            size="sm"
            variant="outline"
            className="gap-1.5"
            onClick={() => void qc.invalidateQueries({ queryKey: ["dashboards", "widget", id] })}
          >
            <RefreshCw className="size-3.5" /> Refresh
          </Button>
          {d.can_edit && (
            <>
              {!me?.demo && (
                <Button size="sm" variant="outline" className="gap-1.5" onClick={() => setSharing(true)}>
                  <Share2 className="size-3.5" /> Share
                </Button>
              )}
              <Button size="icon-sm" variant="ghost" aria-label="Dashboard settings" onClick={() => setEditing(true)}>
                <Settings2 className="size-4" />
              </Button>
              <Button size="icon-sm" variant="ghost" aria-label="Delete dashboard" onClick={() => setDeleting(true)}>
                <Trash2 className="size-4" />
              </Button>
            </>
          )}
        </>
      }
    >
      {d.widgets.length === 0 ? (
        <EmptyState
          icon={LayoutDashboard}
          title="No charts yet"
          description="In the SQL editor, run a saved query, open the Chart tab and choose “Add to dashboard”."
          action={
            <Link href="/editor" className={cn(buttonVariants({ size: "sm", variant: "outline" }), "")}>
              Open the editor
            </Link>
          }
        />
      ) : (
        <div className="grid grid-cols-1 gap-4 md:grid-cols-4">
          {d.widgets.map((w, i) => (
            <WidgetCard
              key={w.id}
              dashboardId={id}
              widget={w}
              canEdit={d.can_edit}
              refetchInterval={refetchInterval}
              isFirst={i === 0}
              isLast={i === d.widgets.length - 1}
              onMove={(dir) => move(i, dir)}
            />
          ))}
        </div>
      )}

      <DashboardSettingsDialog
        open={editing}
        onOpenChange={setEditing}
        title="Dashboard settings"
        submitLabel="Save"
        initial={{ name: d.name, description: d.description, refresh_seconds: d.refresh_seconds }}
        pending={update.isPending}
        error={update.error}
        onSubmit={(input) => update.mutate(input, { onSuccess: () => setEditing(false) })}
      />

      <ShareDialog open={sharing} onOpenChange={setSharing} kind="dashboard" targetId={id} defaultTitle={d.name} />

      <AlertDialog open={deleting} onOpenChange={setDeleting}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Delete “{d.name}”?</AlertDialogTitle>
            <AlertDialogDescription>
              The dashboard and its charts are removed for everyone in the workspace. The saved queries are kept.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              onClick={() =>
                remove.mutate(id, {
                  onSuccess: () => {
                    qc.removeQueries({ queryKey: dashboardKeys.detail(id) });
                    router.push("/dashboards");
                  },
                  onError: (e) => toast.error(e.message),
                })
              }
            >
              Delete dashboard
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </PageContainer>
  );
}
