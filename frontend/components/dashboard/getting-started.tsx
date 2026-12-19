"use client";

import { useState } from "react";
import Link from "next/link";
import { CheckCircle2, Circle, X } from "lucide-react";

import { Button, buttonVariants } from "@/components/ui/button";
import { useMe } from "@/hooks/use-auth";
import { useStats } from "@/hooks/use-library";
import { useWorkspaces } from "@/hooks/use-workspaces";
import { onboardingProgress, onboardingSteps, type OnboardingStepId } from "@/lib/onboarding";
import { useWorkspaceStore } from "@/stores/workspace-store";

const DISMISSED_KEY = "querylab.onboarding.dismissed";

function readDismissed(): boolean {
  try {
    return localStorage.getItem(DISMISSED_KEY) === "1";
  } catch {
    return false;
  }
}

/**
 * Checklist for new accounts on the dashboard. Hidden once every step is
 * done, when dismissed, and in the shared demo account.
 */
export function GettingStarted() {
  const { data: me } = useMe();
  const stats = useStats(30);
  const { data: workspaces } = useWorkspaces();
  const openConnectionDialog = useWorkspaceStore((s) => s.openConnectionDialog);
  const [dismissed, setDismissed] = useState(readDismissed);

  if (dismissed || !me || me.demo || !stats.data || !workspaces) return null;
  const t = stats.data.totals;
  const teammates = workspaces.filter((w) => !w.personal).reduce((n, w) => n + Math.max(0, w.member_count - 1), 0);
  const steps = onboardingSteps({
    connections: t.connections,
    executions: t.executions,
    savedQueries: t.saved_queries,
    teammates,
  });
  const progress = onboardingProgress(steps);
  if (progress === 1) return null;

  const dismiss = () => {
    try {
      localStorage.setItem(DISMISSED_KEY, "1");
    } catch {
      // Private mode: hide for this visit only.
    }
    setDismissed(true);
  };

  const action = (id: OnboardingStepId) => {
    switch (id) {
      case "connect":
        return (
          <Button size="xs" variant="outline" onClick={() => openConnectionDialog()}>
            Add database
          </Button>
        );
      case "query":
      case "save":
        return (
          <Link href="/editor" className={buttonVariants({ size: "xs", variant: "outline" })}>
            Open editor
          </Link>
        );
      case "invite":
        return (
          <Link href="/team" className={buttonVariants({ size: "xs", variant: "outline" })}>
            Team workspace
          </Link>
        );
    }
  };

  return (
    <section aria-labelledby="getting-started" className="mb-4 rounded-lg border border-brand/30 bg-card">
      <div className="flex items-center gap-3 border-b px-4 py-3">
        <h3 id="getting-started" className="text-sm font-medium">
          Getting started
        </h3>
        <div
          className="h-1.5 w-32 rounded-full bg-muted"
          role="progressbar"
          aria-label="Getting started progress"
          aria-valuemin={0}
          aria-valuemax={steps.length}
          aria-valuenow={steps.filter((s) => s.done).length}
        >
          <div className="h-full rounded-full bg-brand" style={{ width: `${progress * 100}%` }} />
        </div>
        <span className="text-xs text-muted-foreground tabular-nums">
          {steps.filter((s) => s.done).length} of {steps.length}
        </span>
        <Button size="icon-xs" variant="ghost" className="ml-auto" onClick={dismiss} aria-label="Dismiss getting started">
          <X className="size-3.5" />
        </Button>
      </div>
      <ol className="divide-y">
        {steps.map((s) => (
          <li key={s.id} className="flex items-center gap-3 px-4 py-2.5">
            {s.done ? (
              <CheckCircle2 className="size-4 shrink-0 text-success" aria-label="Done" />
            ) : (
              <Circle className="size-4 shrink-0 text-muted-foreground" aria-label="To do" />
            )}
            <div className="min-w-0 flex-1">
              <p className={s.done ? "text-sm text-muted-foreground line-through" : "text-sm font-medium"}>{s.title}</p>
              {!s.done && <p className="text-xs text-muted-foreground">{s.description}</p>}
            </div>
            {!s.done && action(s.id)}
          </li>
        ))}
      </ol>
    </section>
  );
}
