import { expect, test } from "@playwright/test";

import { typeQuery } from "./helpers";

/**
 * The landing page and the shared demo account. Needs a deployment with a
 * demo account (see scripts/demo/setup.mjs); skipped otherwise.
 */

test("the landing page is public", async ({ page }) => {
  await page.goto("/");
  await expect(page).toHaveURL(/\/$/);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("The SQL workspace for PostgreSQL teams");
  await expect(page.getByRole("link", { name: "Create a free account" })).toBeVisible();
});

test("anyone can explore the demo in one click", async ({ page }) => {
  const options = await (await page.request.get("/api/auth/options")).json();
  test.skip(!options.demo, "this deployment has no demo account");

  await test.step("open the demo from the landing page", async () => {
    await page.goto("/");
    await page.getByRole("button", { name: "Try the live demo" }).first().click();
    await expect(page).toHaveURL(/\/editor$/);
    await expect(page.getByRole("status").filter({ hasText: "Live demo." })).toBeVisible();
    await expect(page.getByRole("button", { name: "Active database" })).toContainText("Sample company (demo)");
  });

  await test.step("run a read-only query", async () => {
    await typeQuery(page, "select count(*) as orders from sales.orders");
    await page.getByRole("button", { name: "Run", exact: true }).click();
    const results = page.getByLabel("Query results");
    await expect(results).toContainText("orders");
    await expect(page.getByRole("tabpanel", { name: "Results" }).getByText("1 rows")).toBeVisible();
  });

  await test.step("example queries are ready", async () => {
    await page.goto("/saved");
    await expect(page.getByText("Top customers by revenue").first()).toBeVisible();
    await expect(page.getByText("Monthly revenue trend").first()).toBeVisible();
  });

  await test.step("management is turned off", async () => {
    const res = await page.request.post("/api/connections", {
      headers: { "x-querylab-csrf": "1" },
      data: { name: "x", host: "example.com", port: 5432, database: "x", username: "x", password: "x", ssl_mode: "require" },
    });
    expect(res.status()).toBe(403);
    expect((await res.json()).error.code).toBe("demo_account");
    await page.goto("/settings");
    await expect(page.getByText("managed for the shared demo account")).toBeVisible();
  });

  await test.step("leave the demo to sign up", async () => {
    await page.getByRole("button", { name: /Create your free account/ }).click();
    await expect(page).toHaveURL(/\/register$/);
    expect((await page.request.get("/api/auth/me")).status()).toBe(401);
  });
});
