"use client";

import { useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { LayoutDashboard, Plus } from "lucide-react";

import { EmptyState } from "@/components/common/empty-state";
import { PageContainer } from "@/components/common/page-container";
import { DashboardSettingsDialog } from "@/components/dashboards/dashboard-settings-dialog";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCreateDashboard, useDashboards } from "@/hooks/use-dashboards";
import { useActiveWorkspace } from "@/hooks/use-workspaces";
import { formatRelativeTime } from "@/lib/format";

export default function DashboardsPage() {
  const router = useRouter();
  const dashboards = useDashboards();
  const { workspace } = useActiveWorkspace();
  const create = useCreateDashboard();
  const [creating, setCreating] = useState(false);
  const canCreate = !!workspace && workspace.role !== "viewer";

  return (
    <PageContainer
      title="Dashboards"
      description="Charts of saved queries, re-run read-only whenever you open them. Shared with your workspace."
      actions={
        canCreate && (
          <Button size="sm" className="gap-1.5 bg-brand text-brand-foreground hover:bg-brand/85" onClick={() => setCreating(true)}>
            <Plus className="size-3.5" /> New dashboard
          </Button>
        )
      }
    >
      {dashboards.isPending ? (
        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {Array.from({ length: 3 }).map((_, i) => (
            <Skeleton key={i} className="h-28" />
          ))}
        </div>
      ) : dashboards.error ? (
        <p className="text-sm text-destructive">{dashboards.error.message}</p>
      ) : dashboards.data.length === 0 ? (
        <EmptyState
          icon={LayoutDashboard}
          title="No dashboards yet"
          description="Run a query in the SQL editor, open the Chart tab and choose “Add to dashboard” — or start with an empty dashboard."
          action={
            canCreate && (
              <Button size="sm" variant="outline" onClick={() => setCreating(true)}>
                New dashboard
              </Button>
            )
          }
        />
      ) : (
        <ul className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {dashboards.data.map((d) => (
            <li key={d.id}>
              <Link
                href={`/dashboards/${d.id}`}
                className="block h-full rounded-lg border bg-card p-4 transition-colors hover:border-brand/40 hover:bg-accent/30"
              >
                <div className="flex items-center gap-2">
                  <LayoutDashboard className="size-4 shrink-0 text-brand" />
                  <h3 className="truncate text-sm font-medium">{d.name}</h3>
                </div>
                {d.description && <p className="mt-1.5 line-clamp-2 text-xs text-muted-foreground">{d.description}</p>}
                <p className="mt-3 text-[11px] text-muted-foreground">
                  {d.widget_count} {d.widget_count === 1 ? "chart" : "charts"} · updated {formatRelativeTime(d.updated_at)}
                </p>
              </Link>
            </li>
          ))}
        </ul>
      )}

      <DashboardSettingsDialog
        open={creating}
        onOpenChange={setCreating}
        title="New dashboard"
        submitLabel="Create dashboard"
        initial={{ name: "", description: null, refresh_seconds: null }}
        pending={create.isPending}
        error={create.error}
        onSubmit={(input) =>
          create.mutate(input, {
            onSuccess: (d) => {
              setCreating(false);
              router.push(`/dashboards/${d.id}`);
            },
          })
        }
      />
    </PageContainer>
  );
}
