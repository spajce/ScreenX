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

test("settings switches are operable from the keyboard", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();

  const toggle = page.getByRole("switch").first();
  const before = await toggle.getAttribute("aria-checked");
  await toggle.focus();
  await expect(toggle).toBeFocused();
  await page.keyboard.press("Space");

  await expect(toggle).toHaveAttribute("aria-checked", before === "true" ? "false" : "true");
  await expect(page.getByText("Saved", { exact: true })).toBeVisible();
});

test("capture preview opens in-app and closes with Escape", async ({ page }) => {
  await page.goto("/");
  await page.locator("[role='button'][aria-label*=' × ']").first().click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Close preview" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
});

test("recorder HUD states whether the file will have sound", async ({ page }) => {
  await page.goto("/#recorder=1");
  await expect(page.getByText("Silent", { exact: true })).toBeVisible();
  await expect(page.getByText("Audio", { exact: true })).toHaveCount(0);

  await page.goto("/?audio=1#recorder=1");
  await expect(page.getByText("Audio", { exact: true })).toBeVisible();
  await expect(page.getByText("Silent", { exact: true })).toHaveCount(0);
});
