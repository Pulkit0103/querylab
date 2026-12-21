"use client";

import { AlertTriangle, Sparkles } from "lucide-react";
import { toast } from "sonner";

import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import { useAuthOptions } from "@/hooks/use-account";
import { useAssistantUsage, useUpdateWorkspaceAssistant, useWorkspaceAssistant } from "@/hooks/use-assistant";
import { formatNumber } from "@/lib/format";

const PROVIDER_LABEL = { gemini: "Google Gemini", anthropic: "Anthropic" } as const;

/** The workspace's AI assistant switches, its data notice and usage. Hidden when the server has no assistant. */
export function AssistantSettings({ workspaceId }: { workspaceId: string }) {
  const options = useAuthOptions();
  const settings = useWorkspaceAssistant(workspaceId);
  const update = useUpdateWorkspaceAssistant(workspaceId);
  const usage = useAssistantUsage(workspaceId, settings.data?.enabled === true);

  if (options.data?.assistant !== true) return null;
  if (settings.isPending) return <Skeleton className="h-32 rounded-lg" />;
  if (!settings.data) return null;
  const s = settings.data;
  const change = (body: { enabled?: boolean; sample_values?: boolean }, done: string) =>
    update.mutate(body, { onSuccess: () => toast.success(done), onError: (e) => toast.error(e.message) });

  return (
    <section className="space-y-4 rounded-lg border bg-card p-4" aria-labelledby="assistant-settings-title">
      <div className="flex items-center gap-2">
        <Sparkles className="size-4 text-brand" />
        <h3 id="assistant-settings-title" className="text-sm font-medium">
          AI assistant
        </h3>
        <span className="text-xs text-muted-foreground">
          {PROVIDER_LABEL[s.provider]} · {s.model} · {s.tier === "free" ? "free tier" : "paid"}
        </span>
      </div>

      <p className="flex gap-2 rounded-md border bg-muted/40 p-2 text-xs text-muted-foreground">
        <AlertTriangle className="mt-0.5 size-3.5 shrink-0 text-warning" />
        <span>
          {s.data_notice} Members can ask it to explain SQL and fix failed statements. It receives the SQL, error
          messages and the names and types of the tables involved, never query results.
        </span>
      </p>

      <label className="flex items-center justify-between gap-4 text-sm">
        <span>
          Let members use the AI assistant
          {!s.can_manage && <span className="block text-xs text-muted-foreground">Only workspace admins can change this.</span>}
        </span>
        <Switch
          checked={s.enabled}
          disabled={!s.can_manage || update.isPending}
          onCheckedChange={(enabled) => change({ enabled }, enabled ? "AI assistant turned on" : "AI assistant turned off")}
          aria-label="Let members use the AI assistant"
        />
      </label>

      {s.sample_values_allowed && (
        <label className="flex items-center justify-between gap-4 text-sm">
          <span>
            Allow sample values
            <span className="block text-xs text-muted-foreground">
              Lets the assistant read up to 10 distinct values of a column to write better filters. This sends row data.
            </span>
          </span>
          <Switch
            checked={s.sample_values}
            disabled={!s.can_manage || !s.enabled || update.isPending}
            onCheckedChange={(sample_values) =>
              change({ sample_values }, sample_values ? "Sample values allowed" : "Sample values turned off")
            }
            aria-label="Allow sample values"
          />
        </label>
      )}

      {!s.available && s.unavailable_reason && s.enabled && (
        <p className="text-xs text-warning">{s.unavailable_reason}</p>
      )}

      {s.enabled && usage.data && (
        <div className="space-y-1">
          <div className="flex justify-between text-xs text-muted-foreground">
            <span>This month</span>
            <span className="tabular-nums">
              {formatNumber(usage.data.tokens_used)}
              {usage.data.monthly_budget > 0 && ` of ${formatNumber(usage.data.monthly_budget)}`} tokens ·{" "}
              {formatNumber(usage.data.requests)} requests
            </span>
          </div>
          {usage.data.monthly_budget > 0 && (
            <div
              className="h-1.5 overflow-hidden rounded-full bg-muted"
              role="meter"
              aria-label="AI assistant tokens used this month"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={usage.data.percent_used}
            >
              <div
                className={usage.data.warning ? "h-full bg-warning" : "h-full bg-brand"}
                style={{ width: `${usage.data.percent_used}%` }}
              />
            </div>
          )}
          {usage.data.warning && (
            <p className="text-xs text-warning">
              {usage.data.percent_used >= 100
                ? "The monthly allowance is used up; the assistant is paused until next month."
                : "Over 80% of the monthly allowance is used."}
            </p>
          )}
        </div>
      )}
    </section>
  );
}
