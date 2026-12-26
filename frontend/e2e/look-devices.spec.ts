import { expect, test } from "@playwright/test";

import { CONTRACT_ID, SHORT, open } from "./finance-commerce-world";
import { openAs } from "./weighing-mock";

const inOneProject = () =>
  test.skip(() => test.info().project.name !== "desktop", "the test sets its own screen");

test.describe("a touch screen", () => {
  inOneProject();
  test.use({ hasTouch: true, isMobile: true, viewport: { width: 820, height: 1180 } });

  test("keeps the text of a field at 16 px on a tablet, so the page never zooms", async ({ page }) => {
    await openAs(page, "/balanca/tickets");
    await expect(page.getByRole("searchbox")).toHaveCSS("font-size", "16px");
    await open(page, "/comercial/contratos/novo", SHORT);
    await expect(page.getByRole("textbox", { name: /Número do contrato/ })).toHaveCSS("font-size", "16px");
  });
});

test.describe("a computer and a phone", () => {
  inOneProject();

  test("keeps the text of a field at 14 px with a mouse", async ({ page }) => {
    await openAs(page, "/balanca/tickets");
    await expect(page.getByRole("searchbox")).toHaveCSS("font-size", "14px");
  });

  test("keeps the action bar of a form at the edge of the phone at the end of the page", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 660 });
    await open(page, "/comercial/contratos/novo", SHORT);
    const gap = () =>
      page.locator("main [data-bottom-actions]").evaluate((bar) => window.innerHeight - bar.getBoundingClientRect().bottom);
    expect(await gap()).toBeCloseTo(0, 0);
    await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
    expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(0);
    expect(await gap()).toBeCloseTo(0, 0);
  });

  test("draws a link button as an underlined text in forced colors, with no box", async ({ page }) => {
    await page.emulateMedia({ forcedColors: "active" });
    await open(page, `/comercial/contratos/${CONTRACT_ID}`, SHORT);
    const link = page.getByRole("button", { name: "Dar um número" });
    await expect(link).toHaveCSS("border-top-style", "none");
    await expect(link).toHaveCSS("text-decoration-line", "underline");
  });
});
