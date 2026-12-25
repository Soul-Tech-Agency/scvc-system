import { expect, test, type Page } from "@playwright/test";

import { anExpiredExport } from "@/features/data_export/test/factories";

import {
  API_URL,
  DOWNLOAD_NAME,
  EXPORTS_PATH,
  exportsPage,
  openExports,
  ready,
  reply,
} from "./data-export-mock";
import { focusIndicatorProblems, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { tabTo } from "./support/keyboard";

async function focusedDescription(page: Page): Promise<string> {
  return page.evaluate(() => {
    const active = document.activeElement;
    if (!active) return "nothing";
    const label = active.getAttribute("aria-label") ?? active.textContent ?? "";
    return `${active.tagName.toLowerCase()}:${label.trim().slice(0, 60)}`;
  });
}

test.describe("company data exports, keyboard", () => {
  test("reaches the download in reading order, with a visible focus, and downloads with Enter", async ({ page }) => {
    await openExports(page);
    await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeVisible();
    await page.route(`${API_URL}/company-exports/${ready.id}/download`, (route) =>
      route.fulfill({
        status: 200,
        headers: {
          "content-type": "application/zip",
          "content-disposition": 'attachment; filename="Cerealista-Antiga-11222333000181-2026-10-15.zip"',
        },
        body: "PK",
      }),
    );

    const stops: string[] = [];
    const link = page.getByRole("link", { name: DOWNLOAD_NAME });
    for (let stop = 0; stop < 12; stop += 1) {
      await page.keyboard.press("Tab");
      stops.push(await focusedDescription(page));
      if (await link.evaluate((element) => element === document.activeElement)) break;
    }

    await expect(link).toBeFocused();
    const back = stops.findIndex((stop) => stop.includes("Voltar para Cerealista Boa Safra"));
    const crumb = stops.findIndex((stop) => stop === "a:Companhias");
    expect(back).toBeGreaterThanOrEqual(0);
    expect(crumb).toBeGreaterThan(back);
    expect(stops.length - 1).toBeGreaterThan(crumb);
    expect(stops.filter((stop) => stop.startsWith("button:") && !stop.includes("Lauro"))).toEqual([]);

    const download = page.waitForEvent("download");
    await page.keyboard.press("Enter");
    expect((await download).suggestedFilename()).toBe("Cerealista-Antiga-11222333000181-2026-10-15.zip");
    await expect(page).toHaveURL(EXPORTS_PATH);
    await expect(link).toBeFocused();
  });

  test("skips to the content and goes from the breadcrumb to the download", async ({ page }) => {
    await openExports(page);
    await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeVisible();

    await page.keyboard.press("Tab");
    await expect(page.getByRole("link", { name: "Ir para o conteúdo" })).toBeFocused();
    await page.keyboard.press("Enter");
    await page.keyboard.press("Tab");

    await expect(page.getByRole("link", { name: "Companhias" }).first()).toBeFocused();
    await tabTo(page, page.getByRole("link", { name: DOWNLOAD_NAME }), 6);
    await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeFocused();
  });

  test("shows a focus indicator on every stop of the page", { tag: "@visual" }, async ({ page }) => {
    await openExports(page);
    await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeVisible();

    expect(await focusIndicatorProblems(page, 8)).toEqual([]);
  });

  test("leaves a file being built and an expired file out of the tab order", async ({ page }) => {
    await openExports(page);
    await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeVisible();
    const main = page.getByRole("main");

    await expect(main.getByRole("link").and(page.locator(":not([aria-current])"))).toHaveCount(2);
    await expect(main.getByRole("button")).toHaveCount(0);
  });

  test("opens the user menu with the keyboard, offers Dados exportados, and gives the focus back on Escape", { tag: "@visual" }, async ({
    page,
  }) => {
    await openExports(page, { presence: reply(exportsPage([ready])) });
    await expect(page.getByRole("link", { name: DOWNLOAD_NAME })).toBeVisible();
    const trigger = page.getByRole("button", { name: "Lauro" });

    await trigger.focus();
    await page.keyboard.press("Enter");

    const entry = page.getByRole("menuitem", { name: "Dados exportados" });
    await expect(entry).toHaveAttribute("href", EXPORTS_PATH);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);
    await expect(trigger).toBeFocused();
  });

  test("keeps the shell's link in step with the list: it is there while a file waits and gone once the list has none", async ({
    page,
  }) => {
    await openExports(page, {
      path: "/companhia",
      presence: reply(exportsPage([ready])),
      list: reply(exportsPage([anExpiredExport()])),
    });
    const trigger = page.getByRole("button", { name: "Lauro" });
    await trigger.focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menuitem", { name: "Dados exportados" })).toBeVisible();

    await page.getByRole("menuitem", { name: "Dados exportados" }).click();

    await expect(page).toHaveURL(EXPORTS_PATH);
    await expect(page.getByText("Expirado")).toBeVisible();
    await page.getByRole("button", { name: "Lauro" }).click();
    await expect(page.getByRole("menuitem", { name: "Meu perfil" })).toBeVisible();
    await expect(page.getByRole("menuitem", { name: "Dados exportados" })).toHaveCount(0);
  });
});
