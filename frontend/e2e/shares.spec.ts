import { expect, test } from "@playwright/test";

/**
 * Share a saved query's result as a read-only link, open it without an
 * account, then revoke it. Needs a target database the API may reach
 * (E2E_DATABASE_URL, private networks allowed), like the golden path.
 */
const target = new URL(process.env.E2E_DATABASE_URL ?? "postgres://querylab:querylab@127.0.0.1:5432/querylab");
const headers = { "x-querylab-csrf": "1" };

test("share a query result, view it anonymously and revoke it", async ({ page, browser }) => {
  const email = `share-${Date.now()}@example.com`;
  await page.request.post("/api/auth/register", { headers, data: { email, password: "correct horse battery" } });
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
  const created = await page.request.post("/api/queries", {
    headers,
    data: {
      name: "Numbers",
      connection_id: conn.id,
      sql_content: "select n, n * n as square from generate_series(1, 5) as n",
    },
  });
  expect(created.status()).toBe(201);

  let url = "";
  await test.step("create a link from Saved queries", async () => {
    await page.goto("/saved");
    await page.getByText("Numbers").first().hover();
    await page.getByRole("button", { name: "Share Numbers" }).click();
    const dialog = page.getByRole("dialog", { name: "Share query result" });
    await dialog.getByText("Include the SQL").click();
    await dialog.getByRole("button", { name: "Create link" }).click();
    const link = page.getByRole("dialog", { name: "Link created" }).getByLabel("Share link");
    await expect(link).toHaveValue(/\/share\//);
    url = await link.inputValue();
    await page.keyboard.press("Escape");
  });

  await test.step("anyone with the link sees the snapshot", async () => {
    const anonymous = await browser.newContext();
    const visitor = await anonymous.newPage();
    await visitor.goto(url);
    await expect(visitor.getByRole("heading", { name: "Numbers" })).toBeVisible();
    await expect(visitor.getByLabel("Query results")).toContainText("25");
    await visitor.getByText("SQL", { exact: true }).click();
    await expect(visitor.getByText(/generate_series/)).toBeVisible();
    await anonymous.close();
  });

  await test.step("revoking stops the link", async () => {
    await page.goto("/settings");
    const row = page.getByRole("listitem").filter({ hasText: "Numbers" });
    await expect(row).toContainText("1 view");
    page.once("dialog", (d) => void d.accept());
    await row.getByRole("button", { name: "Revoke" }).click();
    await expect(row).toContainText("revoked");
    const anonymous = await browser.newContext();
    const visitor = await anonymous.newPage();
    await visitor.goto(url);
    await expect(visitor.getByRole("heading", { name: "This link does not work" })).toBeVisible();
    await anonymous.close();
  });
});
