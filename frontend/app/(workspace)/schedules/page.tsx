"use client";

import { useState } from "react";
import { CalendarClock, History, Loader2, MessageSquare, Pencil, Plus, Send, Trash2, Webhook } from "lucide-react";
import { toast } from "sonner";

import { EmptyState } from "@/components/common/empty-state";
import { PageContainer } from "@/components/common/page-container";
import { RunStatusBadge } from "@/components/schedules/run-status";
import { RunsDialog } from "@/components/schedules/runs-dialog";
import { ScheduleDialog } from "@/components/schedules/schedule-dialog";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import { useMe } from "@/hooks/use-auth";
import { useDeleteSchedule, useRunSchedule, useSchedules, useUpdateSchedule } from "@/hooks/use-schedules";
import { useActiveWorkspace } from "@/hooks/use-workspaces";
import { formatRelativeTime } from "@/lib/format";
import { describeCondition, describeTiming } from "@/lib/schedules";
import type { Schedule } from "@/types/schedules";

function ScheduleRow({
  schedule,
  canManage,
  onEdit,
  onHistory,
}: {
  schedule: Schedule;
  canManage: boolean;
  onEdit: () => void;
  onHistory: () => void;
}) {
  const update = useUpdateSchedule();
  const run = useRunSchedule();
  const remove = useDeleteSchedule();
  const Dest = schedule.destination === "slack" ? MessageSquare : Webhook;

  const sendNow = () =>
    run.mutate(schedule.id, {
      onSuccess: (r) =>
        r.status === "delivered"
          ? toast.success("Sent")
          : r.status === "skipped"
            ? toast.info("Not sent: the condition did not match")
            : toast.error(r.error ?? "The run failed"),
      onError: (e) => toast.error(e.message),
    });

  return (
    <li className="flex flex-wrap items-start gap-x-4 gap-y-2 px-4 py-3">
      <div className="min-w-0 flex-1">
        <p className="flex items-center gap-2 text-sm font-medium">
          <span className="truncate">{schedule.name}</span>
        </p>
        <p className="mt-0.5 text-xs text-muted-foreground">
          “{schedule.query_name}” · {describeTiming(schedule)} · {describeCondition(schedule.condition, schedule.threshold)}
        </p>
        <p className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-muted-foreground">
          <span className="flex items-center gap-1">
            <Dest className="size-3" aria-hidden /> {schedule.destination === "slack" ? "Slack" : "Webhook"} · {schedule.destination_host}
          </span>
          {schedule.enabled ? (
            <span>next {formatRelativeTime(schedule.next_run_at)}</span>
          ) : (
            <span className="text-warning">
              off{schedule.consecutive_failures >= 10 ? " after 10 failures in a row" : ""}
            </span>
          )}
          {schedule.last_status && (
            <span className="flex items-center gap-1">
              last: <RunStatusBadge status={schedule.last_status} />
              {schedule.last_run_at && <span>{formatRelativeTime(schedule.last_run_at)}</span>}
            </span>
          )}
          {schedule.created_by_name && <span>by {schedule.created_by_name}</span>}
        </p>
      </div>
      <div className="flex items-center gap-1">
        {canManage && (
          <Switch
            checked={schedule.enabled}
            onCheckedChange={(enabled) =>
              update.mutate({ id: schedule.id, body: { enabled } }, { onError: (e) => toast.error(e.message) })
            }
            aria-label={`${schedule.enabled ? "Turn off" : "Turn on"} ${schedule.name}`}
          />
        )}
        {canManage && (
          <Button size="xs" variant="outline" className="ml-2 gap-1" onClick={sendNow} disabled={run.isPending}>
            {run.isPending ? <Loader2 className="size-3 animate-spin" /> : <Send className="size-3" />} Send now
          </Button>
        )}
        <Button size="icon-sm" variant="ghost" aria-label={`Run history of ${schedule.name}`} onClick={onHistory}>
          <History className="size-3.5" />
        </Button>
        {canManage && (
          <>
            <Button size="icon-sm" variant="ghost" aria-label={`Edit ${schedule.name}`} onClick={onEdit}>
              <Pencil className="size-3.5" />
            </Button>
            <Button
              size="icon-sm"
              variant="ghost"
              aria-label={`Delete ${schedule.name}`}
              className="hover:text-destructive"
              onClick={() => {
                if (window.confirm(`Delete the schedule “${schedule.name}”?`)) {
                  remove.mutate(schedule.id, { onError: (e) => toast.error(e.message) });
                }
              }}
            >
              <Trash2 className="size-3.5" />
            </Button>
          </>
        )}
      </div>
    </li>
  );
}

export default function SchedulesPage() {
  const schedules = useSchedules();
  const { workspace } = useActiveWorkspace();
  const { data: me } = useMe();
  const [dialog, setDialog] = useState<{ open: boolean; editing: Schedule | null }>({ open: false, editing: null });
  const [history, setHistory] = useState<Schedule | null>(null);
  const role = workspace?.role;
  const canCreate = !!role && role !== "viewer" && !me?.demo;
  const isAdmin = role === "owner" || role === "admin";

  return (
    <PageContainer
      title="Schedules"
      description="Run saved queries on a timetable and send the results, or alerts, to Slack or a webhook."
      actions={
        canCreate && (
          <Button
            size="sm"
            className="gap-1.5 bg-brand text-brand-foreground hover:bg-brand/85"
            onClick={() => setDialog({ open: true, editing: null })}
          >
            <Plus className="size-3.5" /> New schedule
          </Button>
        )
      }
    >
      {schedules.isPending ? (
        <Skeleton className="h-40" />
      ) : schedules.error ? (
        <p className="text-sm text-destructive">{schedules.error.message}</p>
      ) : schedules.data.length === 0 ? (
        <EmptyState
          icon={CalendarClock}
          title="No schedules yet"
          description={
            me?.demo
              ? "Schedules send results outside QueryLab, so they are turned off in the demo. Create a free account to try them."
              : "Send a daily report to Slack, or an alert to a webhook when a query finds something."
          }
          action={
            canCreate && (
              <Button size="sm" variant="outline" onClick={() => setDialog({ open: true, editing: null })}>
                New schedule
              </Button>
            )
          }
        />
      ) : (
        <ul className="divide-y rounded-lg border bg-card">
          {schedules.data.map((s) => (
            <ScheduleRow
              key={s.id}
              schedule={s}
              canManage={!me?.demo && (isAdmin || s.created_by === me?.id)}
              onEdit={() => setDialog({ open: true, editing: s })}
              onHistory={() => setHistory(s)}
            />
          ))}
        </ul>
      )}
      <ScheduleDialog
        open={dialog.open}
        editing={dialog.editing}
        onOpenChange={(open) => setDialog((d) => ({ ...d, open }))}
      />
      <RunsDialog schedule={history} onClose={() => setHistory(null)} />
    </PageContainer>
  );
}
