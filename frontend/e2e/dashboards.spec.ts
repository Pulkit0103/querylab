import { expect, test } from "@playwright/test";

/**
 * Charts and dashboards, through the demo account (which comes with an
 * example dashboard). Skipped when the deployment has no demo.
 */
test("explore a dashboard and chart a query onto a new one", async ({ page }) => {
  const options = await (await page.request.get("/api/auth/options")).json();
  test.skip(!options.demo, "this deployment has no demo account");
  await page.request.post("/api/auth/demo", { headers: { "x-querylab-csrf": "1" } });

  await test.step("the example dashboard renders every chart", async () => {
    await page.goto("/dashboards");
    await page.getByRole("link", { name: /Sales overview/ }).click();
    await expect(page.getByRole("heading", { name: "Sales overview" })).toBeVisible();
    const widgets = page.getByRole("region");
    for (const title of ["Revenue by month", "Orders by status", "Revenue by country", "Headcount by department", "Top customers"]) {
      const widget = widgets.filter({ has: page.getByRole("heading", { name: title, exact: true }) });
      await expect(widget.getByText(/^[\d,]+ rows$/)).toBeVisible({ timeout: 30_000 });
      await expect(widget.getByRole("alert")).toHaveCount(0);
    }
    // Any chart can be shown as its data.
    const byStatus = widgets.filter({ has: page.getByRole("heading", { name: "Orders by status", exact: true }) });
    await byStatus.getByRole("button", { name: "Actions for Orders by status" }).click();
    await page.getByRole("menuitem", { name: "Show data" }).click();
    await expect(byStatus.getByRole("table")).toContainText("shipped");
    // Let the menu finish closing before opening another one.
    await expect(page.getByRole("menu")).toHaveCount(0);
  });

  await test.step("open a widget's query and chart it", async () => {
    await page.getByRole("button", { name: "Actions for Revenue by month" }).click();
    await page.getByRole("menu").getByRole("menuitem", { name: "Open query in editor" }).click();
    await expect(page).toHaveURL(/\/editor$/);
    await page.getByRole("button", { name: "Run", exact: true }).click();
    await expect(page.getByRole("tabpanel", { name: "Results" }).getByText(/\d+ rows/)).toBeVisible();
    await page.getByRole("tab", { name: "Chart" }).click();
    // A time series is drawn as a line by default.
    await expect(page.getByRole("radio", { name: "Line" })).toHaveAttribute("aria-checked", "true");
    await page.getByRole("radio", { name: "Bar" }).click();
    await page.getByRole("button", { name: "Add to dashboard" }).click();
  });

  await test.step("add it to a new dashboard", async () => {
    const dialog = page.getByRole("dialog", { name: "Add chart to a dashboard" });
    // The demo already has a dashboard: switch to a new one.
    await dialog.getByLabel("Dashboard").click();
    await page.getByRole("option", { name: "New dashboard…" }).click();
    const name = `E2E board ${Date.now()}`;
    await dialog.getByLabel("New dashboard name").fill(name);
    await dialog.getByLabel("Chart title").fill("Monthly revenue (bars)");
    await dialog.getByRole("button", { name: "Add to dashboard" }).click();
    await expect(dialog).toBeHidden();
    await page.getByRole("button", { name: "Open dashboard" }).click();
    await expect(page.getByRole("heading", { name })).toBeVisible();
    const widget = page.getByRole("region", { name: "Monthly revenue (bars)" });
    await expect(widget.getByText(/^[\d,]+ rows$/)).toBeVisible({ timeout: 30_000 });
  });
});
