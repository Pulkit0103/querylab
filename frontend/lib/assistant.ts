import type { ExecError } from "@/stores/editor-store";
import type { SqlFailure } from "@/types/assistant";

/** A failed statement, as "Fix with AI" sends it. */
export interface FailedStatement {
  sql: string;
  connectionId: string;
  /** Offset of the statement in the editor, to replace it in place. */
  offset: number;
  failure: SqlFailure;
}

function text(value: unknown): string | null {
  return typeof value === "string" && value.trim() ? value : null;
}

/**
 * The statement and PostgreSQL error behind an execution error, or null when
 * the error did not come from the database (timeouts, permissions, network).
 */
export function failedStatement(error: ExecError | null | undefined): FailedStatement | null {
  if (!error || error.code !== "sql_error") return null;
  const d = (error.details ?? {}) as Record<string, unknown>;
  const sql = text(d.sql);
  const connectionId = text(d.connectionId);
  const message = text(d.message) ?? text(error.message);
  if (!sql || !connectionId || !message) return null;
  return {
    sql,
    connectionId,
    offset: typeof d.sqlOffset === "number" ? d.sqlOffset : 0,
    failure: {
      message,
      sqlstate: text(d.sqlstate),
      position: typeof d.position === "number" ? d.position : null,
      detail: text(d.detail),
      hint: text(d.hint),
    },
  };
}
