"use client";

import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { RunStatusBadge } from "@/components/schedules/run-status";
import { useScheduleRuns } from "@/hooks/use-schedules";
import { formatDuration, formatNumber, formatRelativeTime } from "@/lib/format";
import type { Schedule } from "@/types/schedules";

export function RunsDialog({ schedule, onClose }: { schedule: Schedule | null; onClose: () => void }) {
  const runs = useScheduleRuns(schedule?.id ?? null);
  return (
    <Dialog open={!!schedule} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>Run history</DialogTitle>
          <DialogDescription>{schedule?.name} · the last 50 runs</DialogDescription>
        </DialogHeader>
        {runs.isPending ? (
          <Skeleton className="h-32" />
        ) : runs.error ? (
          <p className="text-sm text-destructive">{runs.error.message}</p>
        ) : runs.data.length === 0 ? (
          <p className="text-sm text-muted-foreground">It has not run yet.</p>
        ) : (
          <ul className="max-h-[60vh] divide-y overflow-y-auto rounded-md border">
            {runs.data.map((r) => (
              <li key={r.id} className="px-3 py-2 text-xs">
                <div className="flex items-center gap-2">
                  <RunStatusBadge status={r.status} />
                  <span className="text-muted-foreground">
                    {new Date(r.started_at).toLocaleString()} ({formatRelativeTime(r.started_at)})
                  </span>
                  {r.manual && <span className="text-muted-foreground">· sent manually</span>}
                  <span className="ml-auto text-muted-foreground tabular-nums">
                    {r.row_count !== null && `${formatNumber(r.row_count)} rows · `}
                    {formatDuration(r.duration_ms)}
                  </span>
                </div>
                {r.error && <p className="mt-1 font-mono text-[11px] break-words text-destructive">{r.error}</p>}
              </li>
            ))}
          </ul>
        )}
      </DialogContent>
    </Dialog>
  );
}
