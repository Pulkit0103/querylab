import { expect, test } from "@playwright/test";

/**
 * The admin console: hidden from ordinary accounts; a platform admin sees
 * usage and suspends and reinstates an account. The admin account comes from
 * E2E_ADMIN_EMAIL / E2E_ADMIN_PASSWORD (CI creates it); skipped otherwise.
 */
const headers = { "x-querylab-csrf": "1" };
const adminEmail = process.env.E2E_ADMIN_EMAIL;
const adminPassword = process.env.E2E_ADMIN_PASSWORD;

test("ordinary accounts do not see the admin console", async ({ page }) => {
  await page.request.post("/api/auth/register", {
    headers,
    data: { email: `plain-${Date.now()}@example.com`, password: "correct horse battery" },
  });
  await page.goto("/settings");
  await expect(page.getByRole("link", { name: "Settings" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Admin" })).toHaveCount(0);
  expect((await page.request.get("/api/admin/overview")).status()).toBe(404);
  await page.goto("/admin");
  await expect(page.getByText("Not available")).toBeVisible();
});

test("an admin suspends and reinstates an account", async ({ page, browser }) => {
  test.skip(!adminEmail || !adminPassword, "no admin account configured");
  // The account to suspend, in its own browser.
  const email = `suspend-me-${Date.now()}@example.com`;
  const victim = await browser.newContext();
  const victimPage = await victim.newPage();
  await victimPage.request.post("/api/auth/register", { headers, data: { email, password: "correct horse battery" } });
  expect((await victimPage.request.get("/api/auth/me")).status()).toBe(200);

  await page.request.post("/api/auth/login", { headers, data: { email: adminEmail, password: adminPassword } });
  await page.goto("/admin");
  await expect(page.getByRole("link", { name: "Admin" })).toBeVisible();
  await expect(page.getByText("Active users, 7 days")).toBeVisible();

  await page.getByRole("tab", { name: "Users" }).click();
  await page.getByLabel("Search by email or name").fill(email);
  const row = page.getByRole("tabpanel", { name: "Users" }).getByRole("listitem").filter({ hasText: email });
  await expect(row).toBeVisible();
  page.once("dialog", (d) => void d.accept("E2E test"));
  await row.getByRole("button", { name: "Suspend" }).click();
  await expect(row).toContainText("suspended");
  await expect(row).toContainText("reason: E2E test");

  // Their session ends and they cannot sign back in.
  expect((await victimPage.request.get("/api/auth/me")).status()).toBe(401);
  const login = await victimPage.request.post("/api/auth/login", { headers, data: { email, password: "correct horse battery" } });
  expect(login.status()).toBe(403);

  await row.getByRole("button", { name: "Reinstate" }).click();
  await expect(row).not.toContainText("suspended");
  const again = await victimPage.request.post("/api/auth/login", { headers, data: { email, password: "correct horse battery" } });
  expect(again.status()).toBe(200);
  await victim.close();
});
