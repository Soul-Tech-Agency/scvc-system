import { expect, test } from "@playwright/test";

import { openAs } from "./weighing-mock";

test.describe("App shell with the keyboard only", () => {
  test("walks skip link, sidebar items in visual order, header controls and then the content", async ({ page }) => {
    // ~55 Tab stops, each checked by state: needs more than the default 30s when the machine is busy.
    test.slow();
    await openAs(page, "/balanca/tickets");

    const skip = page.getByRole("link", { name: "Ir para o conteúdo" });
    await expect(skip).toBeAttached();

    // Sidebar items as laid out on screen (phone: the menu is closed, so there are none).
    const nav = page.getByRole("navigation", { name: "Menu principal" });
    const items = await nav.getByRole("link").evaluateAll((links) =>
      links
        .map((link) => ({ name: link.textContent?.trim() ?? "", top: link.getBoundingClientRect().top, visible: link.getClientRects().length > 0 }))
        .filter((link) => link.visible),
    );
    const visualOrder = [...items].sort((a, b) => a.top - b.top).map((item) => item.name);
    expect(items.map((item) => item.name)).toEqual(visualOrder);

    await page.keyboard.press("Tab");
    await expect(skip).toBeFocused();

    const sidebarLinks = nav.getByRole("link");
    for (const [index, item] of items.entries()) {
      await page.keyboard.press("Tab");
      await expect(sidebarLinks.filter({ visible: true }).nth(index), `sidebar stop ${index + 1}: ${item.name}`).toBeFocused();
    }

    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: "Abrir ou fechar o menu" })).toBeFocused();

    // Header controls come before the content; keep tabbing until focus enters <main>.
    const main = page.getByRole("main");
    const firstInContent = main.locator('a[href], button:not([disabled]), input:not([disabled]), [tabindex="0"]').first();
    await expect(firstInContent).toBeVisible();
    const inMain = () => page.evaluate(() => document.querySelector("main")?.contains(document.activeElement) ?? false);
    for (let stop = 0; stop < 8 && !(await inMain()); stop += 1) {
      await page.keyboard.press("Tab");
    }
    await expect(firstInContent).toBeFocused();
  });
});
