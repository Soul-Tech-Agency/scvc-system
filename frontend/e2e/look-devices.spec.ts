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
});
