"use client";

import { LayoutDashboard, Link2Off, Loader2, RefreshCw, Table2 } from "lucide-react";
import { toast } from "sonner";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useRefreshShare, useRevokeShare, useShares } from "@/hooks/use-shares";
import { formatNumber, formatRelativeTime } from "@/lib/format";
import { shareStatus } from "@/types/shares";

/** Settings → links shared from the active workspace, with refresh and revoke. */
export function ShareLinksSection() {
  const shares = useShares();
  const refresh = useRefreshShare();
  const revoke = useRevokeShare();

  return (
    <section id="share-links" className="scroll-mt-6 rounded-lg border bg-card">
      <div className="border-b px-4 py-3">
        <h3 className="text-sm font-medium">Share links</h3>
        <p className="mt-0.5 text-xs text-muted-foreground">
          Read-only snapshots shared from this workspace. Create them from a saved query or a dashboard.
        </p>
      </div>
      {shares.isPending ? (
        <div className="space-y-2 p-4">
          <Skeleton className="h-10" />
          <Skeleton className="h-10" />
        </div>
      ) : shares.error ? (
        <p className="p-4 text-sm text-destructive">{shares.error.message}</p>
      ) : shares.data.length === 0 ? (
        <p className="p-4 text-sm text-muted-foreground">Nothing shared yet.</p>
      ) : (
        <ul className="divide-y">
          {shares.data.map((s) => {
            const status = shareStatus(s);
            const Icon = s.kind === "dashboard" ? LayoutDashboard : Table2;
            const busy = (refresh.isPending && refresh.variables === s.id) || (revoke.isPending && revoke.variables === s.id);
            return (
              <li key={s.id} className="flex flex-wrap items-center gap-x-3 gap-y-1 px-4 py-2.5">
                <Icon className="size-4 shrink-0 text-muted-foreground" />
                <div className="min-w-0 flex-1">
                  <p className="flex items-center gap-2 truncate text-sm">
                    <span className="truncate">{s.title}</span>
                    {status !== "active" && (
                      <Badge variant="outline" className="text-[10px]">
                        {status}
                      </Badge>
                    )}
                    {s.include_sql && (
                      <Badge variant="outline" className="text-[10px]">
                        SQL
                      </Badge>
                    )}
                  </p>
                  <p className="text-[11px] text-muted-foreground">
                    {s.created_by_name ? `${s.created_by_name} · ` : ""}snapshot {formatRelativeTime(s.snapshot_at)} ·{" "}
                    {formatNumber(s.view_count)} {s.view_count === 1 ? "view" : "views"}
                    {s.expires_at && status === "active" ? ` · expires ${formatRelativeTime(s.expires_at)}` : ""}
                  </p>
                </div>
                {status === "active" && (
                  <div className="flex items-center gap-1">
                    {busy && <Loader2 className="size-3.5 animate-spin text-muted-foreground" />}
                    <Button
                      size="xs"
                      variant="ghost"
                      className="gap-1"
                      disabled={busy}
                      onClick={() =>
                        refresh.mutate(s.id, {
                          onSuccess: () => toast.success("Snapshot refreshed"),
                          onError: (e) => toast.error(e.message),
                        })
                      }
                    >
                      <RefreshCw className="size-3" /> Refresh
                    </Button>
                    <Button
                      size="xs"
                      variant="ghost"
                      className="gap-1 hover:text-destructive"
                      disabled={busy}
                      onClick={() => {
                        if (window.confirm(`Revoke the link to “${s.title}”? It stops working for everyone.`)) {
                          revoke.mutate(s.id, { onError: (e) => toast.error(e.message) });
                        }
                      }}
                    >
                      <Link2Off className="size-3" /> Revoke
                    </Button>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
