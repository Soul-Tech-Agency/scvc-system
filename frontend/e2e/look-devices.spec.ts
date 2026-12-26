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
    await expect(page.getByRole("search").getByRole("textbox")).toHaveCSS("font-size", "16px");
    await open(page, "/comercial/contratos/novo", SHORT);
    await expect(page.getByRole("textbox", { name: /Número do contrato/ })).toHaveCSS("font-size", "16px");
  });
});

test.describe("a computer and a phone", () => {
  inOneProject();

  test("keeps the text of a field at 14 px with a mouse", async ({ page }) => {
    await openAs(page, "/balanca/tickets");
    await expect(page.getByRole("search").getByRole("textbox")).toHaveCSS("font-size", "14px");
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

  test("prints a list with its title, notices and rows, and without filters, menus and actions", async ({ page }) => {
    await openAs(page, "/balanca/tickets");
    const menu = page.getByRole("button", { name: /^Ações do ticket/ }).first();
    const filters = page.getByRole("group", { name: "Filtros da lista" });
    const create = page.getByRole("link", { name: "Novo ticket manual" });
    for (const each of [menu, filters, create]) await expect(each).toBeVisible();

    await page.emulateMedia({ media: "print" });

    for (const each of [menu, filters, create]) await expect(each).toBeHidden();
    await expect(page.getByRole("heading", { level: 1, name: "Tickets" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Tickets que precisam de você" })).toBeVisible();
    await expect(page.getByRole("link", { name: "48213" })).toBeVisible();
    await expect(page.getByRole("row").filter({ hasText: "48213" })).toHaveCSS("break-inside", "avoid");
  });

  test("prints one line with the filters and the search that narrow a list", async ({ page }) => {
    const line = page.locator("[data-slot=filters-on-paper]");
    await openAs(
      page,
      "/balanca/tickets?periodo=personalizado&de=2026-12-01&ate=2026-12-31&situacao=posted&origem=manual&busca=48213",
    );
    await expect(line).toHaveCount(1);
    await expect(line).toBeHidden();

    await page.emulateMedia({ media: "print" });

    await expect(line).toBeVisible();
    await expect(line).toHaveAttribute(
      "data-text",
      "Filtros: Busca “48213”, Período 01/12/2026 a 31/12/2026, Situação No estoque, Origem Manual",
    );
    await expect(page.getByRole("group", { name: "Filtros da lista" })).toBeHidden();
  });

  for (const [path, text] of [
    ["/financeiro/contas-a-pagar", "Filtros: Situação Em aberto"],
    ["/parceiros?tipo=producer&incompletos=sim", "Filtros: Tipo Produtor, Só incompletos"],
    ["/estoque/safras?cultura=soybean&vigente_em=2026-12-01", "Filtros: Cultura Soja, Vigente em 01/12/2026"],
  ] as const) {
    test(`prints from a phone every filter that narrows ${path.split("?")[0]}`, async ({ page }) => {
      await page.setViewportSize({ width: 390, height: 800 });
      await open(page, path, SHORT);
      await page.emulateMedia({ media: "print" });
      const line = page.locator("[data-slot=filters-on-paper]");
      await expect(line).toBeVisible();
      await expect(line).toHaveAttribute("data-text", text);
    });
  }

  for (const width of [360, 1280]) {
    for (const [path, row] of [
      ["/balanca/tickets?periodo=todos", "48213"],
      ["/comercial/compras?periodo=todos", null],
      ["/comercial/contratos?situacao=todos", null],
    ] as const) {
      test(`prints no line of filters when the list is whole: ${path} at ${width}`, async ({ page }) => {
        await page.setViewportSize({ width, height: 800 });
        if (row) await openAs(page, path);
        else await open(page, path, SHORT);
        await expect(page.getByRole("group", { name: "Filtros da lista" })).toBeVisible();
        await expect(page.getByText(/(Período|Meses): (Período|Meses):/)).toHaveCount(0);
        await page.emulateMedia({ media: "print" });
        if (row) await expect(page.getByRole("link", { name: row })).toBeVisible();
        await expect(page.locator("[data-slot=filters-on-paper]")).toHaveCount(0);
      });
    }
  }

  test("prints the pressed toggle that narrows a list, and not the others", async ({ page }) => {
    await openAs(page, "/balanca/revisao");
    const shown = page.getByRole("group", { name: "Mostrar" });
    const pressed = shown.getByRole("button", { name: /^Para revisar/ });
    const other = shown.getByRole("button", { name: /^Sem motivo/ });
    await expect(pressed).toBeVisible();
    await expect(other).toBeVisible();

    await page.emulateMedia({ media: "print" });

    await expect(pressed).toBeVisible();
    await expect(other).toBeHidden();
  });

  test("prints the value chosen in a form", async ({ page }) => {
    await open(page, "/comercial/contratos/novo", SHORT);
    await page.emulateMedia({ media: "print" });
    await expect(page.locator("main [role=combobox]").first()).toBeVisible();
    await expect(page.getByRole("button", { name: "Continuar" })).toBeHidden();
  });
});
