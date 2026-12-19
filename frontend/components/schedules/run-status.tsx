import { CheckCircle2, MinusCircle, XCircle } from "lucide-react";

import { cn } from "@/lib/utils";
import type { RunStatus } from "@/types/schedules";

const STYLES: Record<RunStatus, { label: string; icon: typeof CheckCircle2; className: string }> = {
  delivered: { label: "Delivered", icon: CheckCircle2, className: "text-success" },
  skipped: { label: "Not sent (condition not met)", icon: MinusCircle, className: "text-muted-foreground" },
  failed: { label: "Failed", icon: XCircle, className: "text-destructive" },
};

/** A run's outcome, with an icon and words (never color alone). */
export function RunStatusBadge({ status }: { status: RunStatus }) {
  const s = STYLES[status];
  const Icon = s.icon;
  return (
    <span className={cn("inline-flex items-center gap-1 font-medium", s.className)}>
      <Icon className="size-3.5" aria-hidden /> {s.label}
    </span>
  );
}
