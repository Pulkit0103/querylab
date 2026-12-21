/** The AI SQL assistant (mirrors `models::assistant`). */

export type AssistantAction = "explain" | "fix";

export interface AssistantReply {
  action: AssistantAction;
  /** Suggested SQL; empty for Explain. */
  sql: string;
  /** Markdown. */
  explanation: string;
  assumptions: string[];
  warnings: string[];
  changes_data: boolean;
  provider: "gemini" | "anthropic";
  model: string;
  usage: { input_tokens: number; output_tokens: number };
}

/** The error PostgreSQL reported for a failed statement. */
export interface SqlFailure {
  message: string;
  sqlstate?: string | null;
  position?: number | null;
  detail?: string | null;
  hint?: string | null;
}

export interface WorkspaceAssistant {
  available: boolean;
  unavailable_reason: string | null;
  enabled: boolean;
  sample_values: boolean;
  sample_values_allowed: boolean;
  can_manage: boolean;
  provider: "gemini" | "anthropic";
  tier: "free" | "paid";
  model: string;
  data_notice: string;
}

export interface AssistantUsage {
  workspace_id: string;
  month_start: string;
  tokens_used: number;
  requests: number;
  /** Tokens per month; 0 means no limit. */
  monthly_budget: number;
  percent_used: number;
  warning: boolean;
}
