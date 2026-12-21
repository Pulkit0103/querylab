import { expect, request, test } from "@playwright/test";

/** Create an API token in Settings and use it the way a script would. */
const headers = { "x-querylab-csrf": "1" };

test("create an API token and call the API with it", async ({ page, baseURL }) => {
  const email = `token-${Date.now()}@example.com`;
  await page.request.post("/api/auth/register", { headers, data: { email, password: "correct horse battery" } });

  await page.goto("/settings");
  await page.getByRole("button", { name: "New token" }).click();
  const dialog = page.getByRole("dialog", { name: "New API token" });
  await dialog.getByLabel("Name").fill("E2E script");
  await dialog.getByText("Read", { exact: true }).click();
  await dialog.getByRole("button", { name: "Create token" }).click();
  const secret = await page.getByRole("dialog", { name: "Token created" }).getByLabel("API token").inputValue();
  expect(secret).toMatch(/^ql_pat_/);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("listitem").filter({ hasText: "E2E script" })).toContainText("never used");

  // A script: no cookies, no CSRF header, just the token.
  const script = await request.newContext({ baseURL, extraHTTPHeaders: { Authorization: `Bearer ${secret}` } });
  const me = await script.get("/api/auth/me");
  expect(me.status()).toBe(200);
  expect((await me.json()).email).toBe(email);
  // The read scope cannot change anything.
  const denied = await script.post("/api/queries", { data: { name: "x", sql_content: "select 1" } });
  expect(denied.status()).toBe(403);
  const spec = await script.get("/api/openapi.json");
  expect((await spec.json()).info.title).toBe("QueryLab API");
  await script.dispose();

  await page.reload();
  const row = page.getByRole("listitem").filter({ hasText: "E2E script" });
  await expect(row).toContainText("used");
  page.once("dialog", (d) => void d.accept());
  await row.getByRole("button", { name: "Revoke" }).click();
  await expect(row).toContainText("revoked");
});
