import { expect, test } from "@playwright/test";

import { typeQuery } from "./helpers";

/**
 * The AI assistant: a workspace admin turns it on, then explains a query and
 * fixes a failed one. CI points the API at e2e/mock-gemini.mjs; without an
 * assistant on the server the test is skipped.
 */

const target = new URL(process.env.E2E_DATABASE_URL ?? "postgres://querylab:querylab@127.0.0.1:5432/querylab");
target.searchParams.set("sslmode", "disable");

const password = "correct horse battery staple";
const email = `e2e-ai-${Date.now()}-${Math.floor(Math.random() * 1e6)}@example.com`;

test("turn the assistant on, explain a query and fix a failed one", async ({ page }) => {
  const options = await (await page.request.get("/api/auth/options")).json();
  test.skip(options.assistant !== true, "The API has no AI assistant configured.");

  await test.step("create an account with a database", async () => {
    await page.goto("/register");
    await page.getByLabel("Name").fill("Assistant Tester");
    await page.getByLabel("Email").fill(email);
    await page.getByLabel("Password").fill(password);
    await page.getByRole("button", { name: "Create account" }).click();
    await expect(page).toHaveURL(/\/editor$/);

    await page.getByRole("button", { name: "Add database" }).click();
    const dialog = page.getByRole("dialog", { name: "Add PostgreSQL connection" });
    await dialog.getByLabel("Connection string").fill(target.toString());
    await dialog.getByLabel("Display name").fill("AI database");
    await dialog.getByRole("button", { name: "Save connection" }).click();
    await expect(dialog).toBeHidden();
  });

  await test.step("the assistant is off until an admin turns it on", async () => {
    await expect(page.getByRole("button", { name: "Explain with AI" })).toHaveCount(0);
    await page.goto("/team");
    const toggle = page.getByRole("switch", { name: "Let members use the AI assistant" });
    await expect(page.getByText(/free tier/).first()).toBeVisible();
    await expect(toggle).not.toBeChecked();
    await toggle.click();
    await expect(toggle).toBeChecked();
    await expect(page.getByText("AI assistant turned on")).toBeVisible();
  });

  await test.step("explain a query", async () => {
    await page.goto("/editor");
    await typeQuery(page, "select 6 * 7 as answer");
    await page.getByRole("button", { name: "Explain with AI" }).click();
    const dialog = page.getByRole("dialog", { name: "Explain with AI" });
    await expect(dialog.getByText("one row")).toBeVisible();
    await expect(dialog.getByText("Computes")).toBeVisible();
    await expect(dialog.getByLabel("Suggested SQL")).toHaveCount(0);
    await expect(dialog.getByText(/Answered by Google Gemini .* 160 tokens/)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
  });

  await test.step("fix a failed statement and run the fix", async () => {
    await typeQuery(page, "select * from e2e_missing_table");
    await page.getByRole("button", { name: "Run", exact: true }).click();
    await page.getByRole("button", { name: "Fix with AI" }).click();
    const dialog = page.getByRole("dialog", { name: "Fix with AI" });
    await expect(dialog.getByLabel("Suggested SQL")).toHaveText("select 42 as fixed_answer");
    await expect(dialog.getByText("The missing table was a typo.")).toBeVisible();
    await dialog.getByRole("button", { name: "Replace statement" }).click();
    await expect(dialog).toBeHidden();

    await page.getByRole("button", { name: "Run", exact: true }).click();
    const results = page.getByLabel("Query results");
    await expect(results).toContainText("fixed_answer");
    await expect(results).toContainText("42");
  });

  await test.step("usage shows on the team page", async () => {
    await page.goto("/team");
    await expect(page.getByText(/320 of 2,000,000 tokens · 2 requests/)).toBeVisible();
  });
});
