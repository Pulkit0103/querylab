// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { AssistantDialog } from "@/components/assistant/assistant-dialog";
import { Markdown, parseBlocks } from "@/components/assistant/markdown";
import { ResultsPanel } from "@/components/results/results-panel";
import { ApiError } from "@/lib/api-client";
import { failedStatement } from "@/lib/assistant";
import { useEditorStore } from "@/stores/editor-store";
import type { AssistantReply } from "@/types/assistant";

afterEach(cleanup);

const reply: AssistantReply = {
  action: "fix",
  sql: "select name from public.departments",
  explanation: "The table is `departments`, not **departmens**.",
  assumptions: ["You meant the public schema."],
  warnings: [],
  changes_data: false,
  provider: "gemini",
  model: "gemini-3.8-flash",
  usage: { input_tokens: 100, output_tokens: 50 },
};

function dialog(props: Partial<Parameters<typeof AssistantDialog>[0]> = {}) {
  const handlers = { onInsert: vi.fn(), onReplace: vi.fn(), onRetry: vi.fn(), onOpenChange: vi.fn() };
  render(
    <AssistantDialog open action="fix" pending={false} error={null} reply={reply} {...handlers} {...props} />,
  );
  return handlers;
}

describe("Markdown", () => {
  it("parses paragraphs, lists and code", () => {
    const blocks = parseBlocks("Lists names.\n\n- joins `a`\n- filters\n\n1. first\n2. second\n\n```sql\nselect 1\n```");
    expect(blocks.map((b) => b.kind)).toEqual(["p", "ul", "ol", "code"]);
    expect(blocks[1]).toEqual({ kind: "ul", items: ["joins `a`", "filters"] });
    expect(blocks[3]).toEqual({ kind: "code", text: "select 1" });
  });

  it("never renders HTML from the model", () => {
    const { container } = render(<Markdown source={'<img src=x onerror="alert(1)"> **bold** `code`'} />);
    expect(container.querySelector("img")).toBeNull();
    expect(container.querySelector("strong")?.textContent).toBe("bold");
    expect(container.querySelector("code")?.textContent).toBe("code");
    expect(container.textContent).toContain("<img");
  });
});

describe("failedStatement", () => {
  it("reads the statement and database error behind a failure", () => {
    const failed = failedStatement({
      code: "sql_error",
      message: "relation does not exist",
      details: {
        message: 'relation "x" does not exist',
        sqlstate: "42P01",
        position: 15,
        hint: null,
        sql: "select * from x",
        connectionId: "c1",
        sqlOffset: 7,
      },
    });
    expect(failed).toEqual({
      sql: "select * from x",
      connectionId: "c1",
      offset: 7,
      failure: { message: 'relation "x" does not exist', sqlstate: "42P01", position: 15, detail: null, hint: null },
    });
  });

  it("ignores errors that did not come from the database", () => {
    expect(failedStatement({ code: "query_timeout", message: "timeout", details: { sql: "x", connectionId: "c" } })).toBeNull();
    expect(failedStatement({ code: "sql_error", message: "boom", details: {} })).toBeNull();
    expect(failedStatement(null)).toBeNull();
  });
});

describe("Fix with AI in the results panel", () => {
  const failedRun = (code: string) =>
    useEditorStore.setState({
      runtime: {
        t1: {
          exec: { status: "error", error: { code, message: "relation does not exist" }, finishedAt: 0 },
          plan: null,
          planSource: null,
          planError: null,
          messages: [],
          view: "messages",
        },
      },
    });

  it("shows on every tab after a database error", () => {
    failedRun("sql_error");
    const fix = vi.fn();
    render(<ResultsPanel tabId="t1" onFixWithAi={fix} />);
    fireEvent.click(screen.getByRole("button", { name: /Fix with AI/ }));
    expect(fix).toHaveBeenCalled();
  });

  it("is hidden for other failures and when the assistant is off", () => {
    failedRun("query_timeout");
    render(<ResultsPanel tabId="t1" onFixWithAi={vi.fn()} />);
    expect(screen.queryByRole("button", { name: /Fix with AI/ })).toBeNull();
    cleanup();
    failedRun("sql_error");
    render(<ResultsPanel tabId="t1" />);
    expect(screen.queryByRole("button", { name: /Fix with AI/ })).toBeNull();
  });
});

describe("AssistantDialog", () => {
  it("shows the fix and applies it only on request", () => {
    const h = dialog();
    expect(screen.getByLabelText("Suggested SQL").textContent).toBe("select name from public.departments");
    expect(screen.getByText("departments").tagName).toBe("CODE");
    expect(screen.getByText("You meant the public schema.")).toBeTruthy();
    expect(screen.getByText(/Google Gemini \(gemini-3.8-flash\) · 150 tokens/)).toBeTruthy();
    expect(h.onReplace).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /Replace statement/ }));
    expect(h.onReplace).toHaveBeenCalledWith("select name from public.departments");
    fireEvent.click(screen.getByRole("button", { name: /Insert at cursor/ }));
    expect(h.onInsert).toHaveBeenCalledWith("select name from public.departments");
  });

  it("labels suggestions that change data", () => {
    dialog({ reply: { ...reply, changes_data: true, warnings: ["Deletes every row."] } });
    expect(screen.getByText("Changes data or schema")).toBeTruthy();
    expect(screen.getByText("Deletes every row.")).toBeTruthy();
  });

  it("explains without offering SQL", () => {
    dialog({ action: "explain", reply: { ...reply, action: "explain", sql: "" }, onReplace: undefined });
    expect(screen.queryByLabelText("Suggested SQL")).toBeNull();
    expect(screen.queryByRole("button", { name: /Replace statement/ })).toBeNull();
  });

  it("offers a retry when the provider is unavailable", () => {
    const h = dialog({
      reply: undefined,
      error: new ApiError(503, "assistant_unavailable", "The AI assistant is busy. Try again in a minute."),
    });
    expect(screen.getByRole("alert").textContent).toContain("busy");
    fireEvent.click(screen.getByRole("button", { name: /Try again/ }));
    expect(h.onRetry).toHaveBeenCalled();
  });

  it("shows progress while waiting", () => {
    dialog({ reply: undefined, pending: true });
    expect(screen.getByRole("status").textContent).toContain("Asking the assistant");
  });
});
