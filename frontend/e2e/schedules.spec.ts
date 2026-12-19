import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";

import { expect, test } from "@playwright/test";

/**
 * Create a schedule in the UI and send it now to a webhook served by this
 * test. Needs the API to allow private networks (local and CI stacks).
 */
const target = new URL(process.env.E2E_DATABASE_URL ?? "postgres://querylab:querylab@127.0.0.1:5432/querylab");
const headers = { "x-querylab-csrf": "1" };

let server: Server;
let received: unknown[] = [];
let hookUrl = "";

test.beforeAll(async () => {
  server = createServer((req, res) => {
    let body = "";
    req.on("data", (chunk) => (body += chunk));
    req.on("end", () => {
      received.push(JSON.parse(body || "null"));
      res.writeHead(200).end("ok");
    });
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  hookUrl = `http://127.0.0.1:${(server.address() as AddressInfo).port}/hook`;
});

test.afterAll(() => new Promise<void>((resolve) => server.close(() => resolve())));

test("schedule a query and send it to a webhook", async ({ page }) => {
  received = [];
  await page.request.post("/api/auth/register", {
    headers,
    data: { email: `schedule-${Date.now()}@example.com`, password: "correct horse battery" },
  });
  const conn = await (
    await page.request.post("/api/connections", {
      headers,
      data: {
        name: "E2E database",
        host: target.hostname,
        port: Number(target.port || 5432),
        database: target.pathname.slice(1),
        username: decodeURIComponent(target.username),
        password: decodeURIComponent(target.password),
        ssl_mode: "disable",
      },
    })
  ).json();
  await page.request.post("/api/queries", {
    headers,
    data: { name: "Squares", connection_id: conn.id, sql_content: "select n, n * n as sq from generate_series(1, 3) n" },
  });

  await page.goto("/schedules");
  await page.getByRole("button", { name: "New schedule" }).first().click();
  const dialog = page.getByRole("dialog", { name: "New schedule" });
  await dialog.getByLabel("Saved query").click();
  await page.getByRole("option", { name: "Squares" }).click();
  await expect(dialog.getByLabel("Name")).toHaveValue("Squares");
  await dialog.getByLabel("Deliver to").click();
  await page.getByRole("option", { name: "Webhook (JSON)" }).click();
  await dialog.getByLabel("URL").fill(hookUrl);
  await dialog.getByRole("button", { name: "Create schedule" }).click();
  await expect(dialog).toBeHidden();

  const row = page.getByRole("listitem").filter({ hasText: "Squares" });
  await expect(row).toContainText("Every day at 09:00 UTC");
  await expect(row).toContainText("127.0.0.1");
  await row.getByRole("button", { name: "Send now" }).click();
  await expect(page.getByText("Sent", { exact: true })).toBeVisible();
  expect(received).toHaveLength(1);
  expect(received[0]).toMatchObject({ event: "schedule.result", schedule: "Squares", row_count: 3, columns: ["n", "sq"] });

  await row.getByRole("button", { name: "Run history of Squares" }).click();
  await expect(page.getByRole("dialog", { name: "Run history" })).toContainText("Delivered");
});
