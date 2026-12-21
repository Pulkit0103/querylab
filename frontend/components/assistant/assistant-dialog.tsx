"use client";

import { AlertTriangle, Copy, Loader2, RefreshCw, Sparkles, TextCursorInput, Replace } from "lucide-react";
import { toast } from "sonner";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import type { ApiError } from "@/lib/api-client";
import type { AssistantAction, AssistantReply } from "@/types/assistant";

import { Markdown } from "./markdown";

const PROVIDER_LABEL = { gemini: "Google Gemini", anthropic: "Anthropic" } as const;

const TITLE: Record<AssistantAction, string> = {
  explain: "Explain with AI",
  fix: "Fix with AI",
};

function Notes({ title, items, warning }: { title: string; items: string[]; warning?: boolean }) {
  if (items.length === 0) return null;
  return (
    <div className={warning ? "rounded-md border border-warning/40 bg-warning/10 p-2" : undefined}>
      <p className="mb-1 flex items-center gap-1.5 text-xs font-medium">
        {warning && <AlertTriangle className="size-3.5 text-warning" />}
        {title}
      </p>
      <ul className="list-disc space-y-0.5 pl-5 text-xs text-muted-foreground">
        {items.map((item, i) => (
          <li key={i}>{item}</li>
        ))}
      </ul>
    </div>
  );
}

export interface AssistantDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  action: AssistantAction;
  pending: boolean;
  error: ApiError | null;
  reply: AssistantReply | undefined;
  onRetry: () => void;
  /** Replaces the statement the suggestion is for (Fix). */
  onReplace?: (sql: string) => void;
  onInsert: (sql: string) => void;
}

export function AssistantDialog(props: AssistantDialogProps) {
  const { reply, error, pending } = props;
  const copy = (sql: string) =>
    void navigator.clipboard.writeText(sql).then(
      () => toast.success("SQL copied to clipboard"),
      () => toast.error("Clipboard access was denied by the browser."),
    );

  return (
    <Dialog open={props.open} onOpenChange={props.onOpenChange}>
      <DialogContent className="max-h-[85vh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Sparkles className="size-4 text-brand" /> {TITLE[props.action]}
          </DialogTitle>
          <DialogDescription>
            Suggestions are text only: nothing runs until you run it. Review them first.
          </DialogDescription>
        </DialogHeader>

        {pending && (
          <div className="flex items-center gap-2 py-8 text-sm text-muted-foreground" role="status">
            <Loader2 className="size-4 animate-spin text-brand" /> Asking the assistant…
          </div>
        )}

        {!pending && error && (
          <div className="space-y-3 py-2" role="alert">
            <p className="text-sm text-destructive">{error.message}</p>
            {(error.code === "assistant_unavailable" || error.status === 0) && (
              <Button size="sm" variant="outline" onClick={props.onRetry}>
                <RefreshCw className="size-3.5" /> Try again
              </Button>
            )}
          </div>
        )}

        {!pending && reply && (
          <div className="space-y-4">
            <Markdown source={reply.explanation} />
            {reply.sql && (
              <div className="space-y-2">
                <div className="flex items-center gap-2">
                  <p className="text-xs font-medium">Suggested SQL</p>
                  {reply.changes_data && (
                    <Badge variant="destructive" className="text-[10px]">
                      Changes data or schema
                    </Badge>
                  )}
                </div>
                <pre
                  className="max-h-64 overflow-auto rounded-md border bg-muted/50 p-2 font-mono text-xs scrollbar-thin"
                  aria-label="Suggested SQL"
                >
                  {reply.sql}
                </pre>
                <div className="flex flex-wrap gap-2">
                  {props.onReplace && (
                    <Button
                      size="sm"
                      className="bg-brand text-brand-foreground hover:bg-brand/85"
                      onClick={() => props.onReplace!(reply.sql)}
                    >
                      <Replace className="size-3.5" /> Replace statement
                    </Button>
                  )}
                  <Button size="sm" variant="outline" onClick={() => props.onInsert(reply.sql)}>
                    <TextCursorInput className="size-3.5" /> Insert at cursor
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => copy(reply.sql)}>
                    <Copy className="size-3.5" /> Copy
                  </Button>
                </div>
              </div>
            )}
            {!reply.sql && reply.changes_data && (
              <p className="flex items-center gap-1.5 text-xs text-warning">
                <AlertTriangle className="size-3.5" /> This statement changes data or the schema.
              </p>
            )}
            <Notes title="Warnings" items={reply.warnings} warning />
            <Notes title="Assumptions" items={reply.assumptions} />
          </div>
        )}

        <DialogFooter className="text-[11px] text-muted-foreground sm:justify-start">
          {reply && !pending
            ? `Answered by ${PROVIDER_LABEL[reply.provider]} (${reply.model}) · ${reply.usage.input_tokens + reply.usage.output_tokens} tokens`
            : "Sends this SQL and the schema of the tables it names, never query results."}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
