import { expect, type Page } from "@playwright/test";

/** Replaces the SQL in the active editor tab. */
export async function typeQuery(page: Page, sql: string) {
  const editor = page.locator(".monaco-editor").first();
  await expect(editor).toBeVisible();
  await editor.click();
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.press("Delete");
  await page.keyboard.type(sql);
  await page.keyboard.press("Escape"); // close any suggestion widget
}
