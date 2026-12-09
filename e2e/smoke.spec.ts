import { expect, test } from "@playwright/test";

test("history loads the mocked library and filters", async ({ page }) => {
  await page.goto("/");

  await expect(page.getByRole("heading", { name: "History" })).toBeVisible();
  const rows = page.locator("[role='button'][aria-label*=' × ']");
  await expect(rows).toHaveCount(6);

  await page.getByRole("textbox", { name: "Search captures" }).fill("terminal");
  await expect(rows).toHaveCount(1);
  await expect(page.getByText("Recording — pnpm test")).toBeVisible();
});

test("settings change the theme and persist it", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();

  await page.getByRole("radio", { name: "Light" }).click();
  await expect(page.locator("html")).toHaveClass(/light/);
  await expect(page.getByText("Saved", { exact: true })).toBeVisible();

  await page.reload();
  await expect(page.locator("html")).toHaveClass(/light/);
});

test("rail navigates between history and settings", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
  await page.getByRole("button", { name: "History" }).click();
  await expect(page.getByRole("heading", { name: "History" })).toBeVisible();
});
