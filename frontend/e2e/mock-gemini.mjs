#!/usr/bin/env node
/**
 * A stand-in for the Gemini `generateContent` endpoint, so the end-to-end
 * tests exercise the AI assistant without an API key or network access.
 *
 * It answers every request by calling `submit_answer`, the way the real model
 * is told to: Explain requests get a short explanation, Fix requests get a
 * corrected statement. It checks the parts of the request the API itself would
 * reject (the key header, the forced function call) so a contract change in
 * the backend fails the tests instead of passing silently.
 *
 *   node e2e/mock-gemini.mjs [--port 8090] [--key test]
 *
 * Point the API at it with GEMINI_BASE_URL=http://127.0.0.1:8090 and
 * GEMINI_API_KEY=test.
 */
import { createServer } from "node:http";
import { parseArgs } from "node:util";

const { values } = parseArgs({
  options: {
    port: { type: "string", default: process.env.MOCK_GEMINI_PORT ?? "8090" },
    key: { type: "string", default: process.env.MOCK_GEMINI_KEY ?? "test" },
  },
});

/** The corrected statement every Fix request gets back. */
const FIXED_SQL = "select 42 as fixed_answer";

function reply(res, status, body) {
  res.writeHead(status, { "content-type": "application/json" });
  res.end(JSON.stringify(body));
}

function error(res, status, message, reason) {
  reply(res, status, { error: { code: status, message, status: reason } });
}

function answer(system) {
  if (system.includes("failed with the error")) {
    return {
      sql: FIXED_SQL,
      explanation: "The table in `FROM` does not exist. The statement now **selects a constant** instead.",
      assumptions: ["The missing table was a typo."],
      warnings: [],
      changes_data: false,
    };
  }
  return {
    sql: "",
    explanation: "Returns **one row** with a single column, `answer`.\n\n- Computes `6 * 7`\n- Reads no tables",
    assumptions: [],
    warnings: [],
    changes_data: false,
  };
}

const server = createServer((req, res) => {
  const route = /^\/v1(?:beta)?\/models\/([^/:]+):generateContent$/.exec(req.url ?? "");
  if (req.method === "GET" && req.url === "/health") return reply(res, 200, { ok: true });
  if (req.method !== "POST" || !route) return error(res, 404, "Not found", "NOT_FOUND");
  if (req.headers["x-goog-api-key"] !== values.key) {
    return error(res, 400, "API key not valid. Please pass a valid API key.", "INVALID_ARGUMENT");
  }

  let raw = "";
  req.setEncoding("utf8");
  req.on("data", (chunk) => (raw += chunk));
  req.on("end", () => {
    let body;
    try {
      body = JSON.parse(raw);
    } catch {
      return error(res, 400, "Invalid JSON payload", "INVALID_ARGUMENT");
    }
    const system = body.systemInstruction?.parts?.map((p) => p.text ?? "").join("\n") ?? "";
    const tool = body.tools?.[0]?.functionDeclarations?.find((f) => f.name === "submit_answer");
    const calling = body.toolConfig?.functionCallingConfig;
    if (!system || !tool?.parametersJsonSchema || !Array.isArray(body.contents) || body.contents.length === 0) {
      return error(res, 400, "Request is missing the system instruction, tool or contents", "INVALID_ARGUMENT");
    }
    if (calling?.mode !== "ANY" || !calling.allowedFunctionNames?.includes("submit_answer")) {
      return error(res, 400, "Expected a forced submit_answer call", "INVALID_ARGUMENT");
    }
    console.log(`generateContent ${route[1]} (${system.includes("failed with the error") ? "fix" : "explain"})`);
    reply(res, 200, {
      candidates: [
        {
          content: {
            role: "model",
            parts: [{ functionCall: { id: "mock-1", name: "submit_answer", args: answer(system) } }],
          },
          finishReason: "STOP",
        },
      ],
      usageMetadata: { promptTokenCount: 120, candidatesTokenCount: 40, totalTokenCount: 160 },
      modelVersion: route[1],
    });
  });
});

server.listen(Number(values.port), "127.0.0.1", () => {
  console.log(`Mock Gemini listening on http://127.0.0.1:${values.port}`);
});
