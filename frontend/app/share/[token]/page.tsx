"use client";

import Link from "next/link";
import { useParams } from "next/navigation";
import { Clock, Link2Off, Loader2, XCircle } from "lucide-react";

import { ChartView } from "@/components/charts/chart-view";
import { Logo } from "@/components/layout/logo";
import { ResultsGrid } from "@/components/results/results-grid";
import { buttonVariants } from "@/components/ui/button";
import { usePublicShare } from "@/hooks/use-shares";
import { formatNumber } from "@/lib/format";
import { cn } from "@/lib/utils";
import type { ResultSnapshot, WidgetSnapshot } from "@/types/shares";

const SPAN = ["", "md:col-span-1", "md:col-span-2", "md:col-span-3", "md:col-span-4"];

function Sql({ sql }: { sql: string }) {
  return (
    <details className="rounded-md border bg-muted/30">
      <summary className="cursor-pointer px-3 py-1.5 text-xs text-muted-foreground">SQL</summary>
      <pre className="overflow-x-auto border-t p-3 font-mono text-[11px] whitespace-pre-wrap">{sql}</pre>
    </details>
  );
}

function Truncated({ result }: { result: ResultSnapshot }) {
  return result.truncated ? (
    <p className="text-[11px] text-warning">Shows the first {formatNumber(result.row_count)} rows.</p>
  ) : null;
}

function WidgetPanel({ widget }: { widget: WidgetSnapshot }) {
  return (
    <section
      aria-label={widget.title}
      className={cn("flex min-w-0 flex-col rounded-lg border bg-card", SPAN[widget.width])}
      style={{ height: widget.height * 150 + (widget.height - 1) * 16 }}
    >
      <h2 className="shrink-0 truncate px-4 pt-3 pb-1 text-sm font-medium">{widget.title}</h2>
      <div className="min-h-0 flex-1 px-2 pb-2">
        {widget.result ? (
          <ChartView config={widget.chart} columns={widget.result.columns} rows={widget.result.rows} />
        ) : (
          <p className="flex h-full items-center justify-center gap-1.5 px-4 text-center text-xs text-destructive">
            <XCircle className="size-4 shrink-0" /> {widget.error ?? "No data"}
          </p>
        )}
      </div>
      {widget.sql && (
        <div className="px-4 pb-3">
          <Sql sql={widget.sql} />
        </div>
      )}
    </section>
  );
}

/** Public, read-only view of a shared snapshot. No account needed. */
export default function SharedPage() {
  const { token } = useParams<{ token: string }>();
  const share = usePublicShare(token);

  return (
    <div className="h-dvh overflow-y-auto">
      <header className="border-b">
        <div className="mx-auto flex h-14 max-w-7xl items-center gap-3 px-4">
          <Link href="/" aria-label="QueryLab home">
            <Logo />
          </Link>
          <span className="ml-auto text-xs text-muted-foreground">Read-only snapshot</span>
        </div>
      </header>
      <main className="mx-auto max-w-7xl px-4 py-6">
        {share.isPending ? (
          <p className="flex items-center gap-2 text-sm text-muted-foreground">
            <Loader2 className="size-4 animate-spin" /> Loading…
          </p>
        ) : share.error ? (
          <div className="mx-auto max-w-md py-16 text-center">
            <Link2Off className="mx-auto size-8 text-muted-foreground" />
            <h1 className="mt-4 text-lg font-semibold">This link does not work</h1>
            <p className="mt-1 text-sm text-muted-foreground">
              {share.error.status === 404
                ? "It may have expired or been revoked. Ask the person who shared it for a new one."
                : share.error.message}
            </p>
          </div>
        ) : (
          <>
            <div className="mb-6">
              <h1 className="text-2xl font-semibold tracking-tight">{share.data.title}</h1>
              {share.data.snapshot.description && (
                <p className="mt-1 text-sm text-muted-foreground">{share.data.snapshot.description}</p>
              )}
              <p className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
                <span className="flex items-center gap-1">
                  <Clock className="size-3.5" /> Snapshot of {new Date(share.data.snapshot_at).toLocaleString()}
                </span>
                {share.data.expires_at && <span>Link expires {new Date(share.data.expires_at).toLocaleDateString()}</span>}
              </p>
            </div>
            {share.data.snapshot.kind === "query" ? (
              <div className="space-y-3">
                {share.data.snapshot.sql && <Sql sql={share.data.snapshot.sql} />}
                <Truncated result={share.data.snapshot.result} />
                <div className="h-[70vh] overflow-hidden rounded-lg border bg-card">
                  <ResultsGrid columns={share.data.snapshot.result.columns} rows={share.data.snapshot.result.rows} />
                </div>
              </div>
            ) : (
              <div className="grid grid-cols-1 gap-4 md:grid-cols-4">
                {share.data.snapshot.widgets.map((w, i) => (
                  <WidgetPanel key={i} widget={w} />
                ))}
              </div>
            )}
          </>
        )}
      </main>
      <footer className="border-t">
        <div className="mx-auto flex max-w-7xl flex-wrap items-center gap-3 px-4 py-5 text-xs text-muted-foreground">
          <span>Shared with QueryLab, the SQL workspace for PostgreSQL teams.</span>
          <Link href="/" className={cn(buttonVariants({ size: "sm", variant: "outline" }), "ml-auto")}>
            Try QueryLab
          </Link>
        </div>
      </footer>
    </div>
  );
}
