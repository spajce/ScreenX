import { expect, test } from "@playwright/test";

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    const key = "screenx.settings.preview";
    if (!localStorage.getItem(key)) {
      localStorage.setItem(key, JSON.stringify({ onboarded: true }));
    }
  });
});

test("first run shows onboarding and remembers the skip", async ({ page }) => {
  await page.addInitScript(() => {
    if (!sessionStorage.getItem("onboarding-seeded")) {
      sessionStorage.setItem("onboarding-seeded", "1");
      localStorage.setItem("screenx.settings.preview", JSON.stringify({ onboarded: false }));
    }
  });
  await page.goto("/");

  await expect(page.getByRole("heading", { name: "Access" })).toBeVisible();
  await page.getByRole("button", { name: "Skip setup" }).first().click();
  await expect(page.getByRole("heading", { name: "History" })).toBeVisible();
  await expect
    .poll(async () =>
      page.evaluate(() => {
        const raw = localStorage.getItem("screenx.settings.preview");
        return raw ? (JSON.parse(raw) as { onboarded?: boolean }).onboarded : null;
      }),
    )
    .toBe(true);

  await page.reload();
  await expect(page.getByRole("heading", { name: "History" })).toBeVisible();
});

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
