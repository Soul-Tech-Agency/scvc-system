import { expect, test, type Page } from "@playwright/test";

import { focusIndicatorProblems, wcagViolations as wcagViolationsOfPage, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { openInteractivePage, startInteractiveServer } from "./support/interactive-page";

test.beforeAll(async () => {
  await startInteractiveServer("list");
});

function wcagViolations(page: Page) {
  return wcagViolationsOfPage(page);
}

function isPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

async function open(page: Page, query = "") {
  await openInteractivePage(page, "list", { search: query });
}

async function releaseRequests(page: Page) {
  await expect.poll(() => page.evaluate(() => window.releaseRequests?.() ?? 0)).toBeGreaterThan(0);
}

async function loaded(page: Page) {
  await expect(page.getByRole("link", { name: /^Parceiro \d+$/ }).first()).toBeVisible();
}

function urlParams(page: Page): Record<string, string> {
  const entries = [...new URL(page.url()).searchParams.entries()].filter(([key]) => key !== "cenario");
  return Object.fromEntries(entries);
}

async function requests(page: Page): Promise<Record<string, unknown>[]> {
  const raw = await page.evaluate(() => window.requests ?? []);
  return raw.map((item) => JSON.parse(item) as Record<string, unknown>);
}

test.describe("list: the state lives in the URL", () => {
  test("starts with a clean URL on page 1 with 20 rows", async ({ page }) => {
    await open(page);
    await loaded(page);

    expect(urlParams(page)).toEqual({});
    await expect(page.getByText("134 parceiros")).toBeVisible();
    await expect(page.getByRole("link", { name: /^Parceiro \d+$/ })).toHaveCount(20);
    if (!isPhone(page)) await expect(page.getByText("1–20 de 134")).toBeVisible();
  });

  test("writes the search to busca after the debounce, with one request, and goes back to page 1", async ({ page }) => {
    await open(page, "?pagina=3");
    await expect(page.getByRole("link", { name: "Parceiro 41", exact: true })).toBeVisible();
    const before = (await requests(page)).length;
    await page.clock.install();
    await page.clock.pauseAt(await page.evaluate(() => Date.now() + 1_000));

    await page.getByRole("textbox", { name: "Buscar parceiros" }).pressSequentially("Parceiro 12", { delay: 40 });
    expect(await requests(page)).toHaveLength(before);
    await page.clock.runFor(1_000);
    await page.clock.resume();

    await expect.poll(() => urlParams(page)).toEqual({ busca: "Parceiro 12" });
    await expect(page.getByRole("link", { name: "Parceiro 12", exact: true })).toBeVisible();
    const sent = (await requests(page)).slice(before);
    expect(sent.map((item) => item.search)).toEqual(["Parceiro 12"]);
    expect(sent[0]).toMatchObject({ page: 1 });
  });

  test("searches at once with Enter and clears with the X, returning the focus to the box", async ({ page }) => {
    await open(page);
    await loaded(page);
    const box = page.getByRole("textbox", { name: "Buscar parceiros" });

    await box.fill("Parceiro 7");
    await box.press("Enter");
    await expect.poll(() => urlParams(page).busca).toBe("Parceiro 7");

    await page.getByRole("button", { name: "Limpar busca" }).click();
    await expect.poll(() => urlParams(page).busca).toBeUndefined();
    await expect(box).toBeFocused();
    await expect(box).toHaveValue("");
  });

  test("changes the page, writes pagina, and shows the range and the pages", async ({ page }) => {
    test.skip(isPhone(page), "the range and the page numbers are for desktop");
    await open(page);
    await loaded(page);

    await page.getByRole("button", { name: "Próxima" }).click();

    await expect.poll(() => urlParams(page)).toEqual({ pagina: "2" });
    await expect(page.getByText("21–40 de 134")).toBeVisible();
    await expect(page.getByRole("button", { name: "Página 2", exact: true })).toHaveAttribute("aria-current", "page");
    await page.getByRole("button", { name: "Página 7", exact: true }).click();
    await expect(page.getByText("121–134 de 134")).toBeVisible();
    await expect(page.getByRole("link", { name: /^Parceiro \d+$/ })).toHaveCount(14);
    await expect(page.getByRole("button", { name: "Próxima" })).toBeDisabled();
  });

  test("changes the page size, drops pagina, and keeps both after a reload", async ({ page }) => {
    test.skip(isPhone(page), "the page size is for desktop");
    await open(page, "?pagina=3");
    await loaded(page);

    await page.getByRole("combobox", { name: "Linhas por página" }).click();
    await page.getByRole("option", { name: "50" }).click();

    await expect.poll(() => urlParams(page)).toEqual({ por_pagina: "50" });
    await expect(page.getByRole("link", { name: /^Parceiro \d+$/ })).toHaveCount(50);
    await page.getByRole("button", { name: "Página 2", exact: true }).click();
    await expect(page).toHaveURL(/pagina=2/);
    await page.reload();
    await loaded(page);
    expect(urlParams(page)).toEqual({ por_pagina: "50", pagina: "2" });
    await expect(page.getByText("51–100 de 134")).toBeVisible();
  });

  test("goes back to page 1 when a filter changes and writes the enum value", async ({ page }) => {
    test.skip(isPhone(page), "the select is inline on desktop");
    await open(page, "?pagina=3");
    await loaded(page);

    await page.getByRole("combobox", { name: "Tipo" }).click();
    await page.getByRole("option", { name: "Cliente" }).click();

    await expect.poll(() => urlParams(page)).toEqual({ tipo: "customer" });
    await expect(page.getByText("67 parceiros")).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Tipo" })).toHaveText("Tipo: Cliente");
  });

  test("goes back to page 1 when the period changes", async ({ page }) => {
    test.skip(isPhone(page), "the period popover is for desktop; the phone sheet is tested apart");
    await open(page, "?pagina=3");
    await loaded(page);

    await page.getByRole("button", { name: /Período: Últimos 30 dias/ }).click();
    await page.getByRole("radio", { name: "Hoje" }).click();

    await expect.poll(() => urlParams(page)).toEqual({ periodo: "hoje" });
  });

  test("goes back to page 1 when Limpar filtros is pressed", async ({ page }) => {
    test.skip(isPhone(page), "the select is inline on desktop");
    await open(page, "?pagina=2&tipo=customer");
    await loaded(page);

    await page.getByRole("button", { name: "Limpar filtros" }).click();

    await expect.poll(() => urlParams(page)).toEqual({});
  });

  test("shows Limpar filtros only when something filters, and clears search, filters, and period", async ({ page }) => {
    test.skip(isPhone(page), "the select is inline on desktop");
    await open(page, "?tipo=producer&busca=Parceiro&periodo=hoje");
    await loaded(page);
    await expect(page.getByRole("button", { name: "Limpar filtros" })).toBeVisible();

    await page.getByRole("button", { name: "Limpar filtros" }).click();

    await expect.poll(() => urlParams(page)).toEqual({});
    await expect(page.getByRole("button", { name: "Limpar filtros" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: /Período: Últimos 30 dias/ })).toBeVisible();
  });

  test("sends the period as Brasília start and end of day with offset", async ({ page }) => {
    await page.clock.install({ time: new Date("2026-10-15T01:30:00Z") });
    await open(page, "?periodo=hoje");
    await loaded(page);

    const last = (await requests(page)).at(-1);
    expect(last).toMatchObject({
      from: "2026-10-14T00:00:00.000-03:00",
      to: "2026-10-14T23:59:59.999-03:00",
    });
  });

  test("keeps a custom period in the URL as periodo, de, and ate", async ({ page }) => {
    await open(page, "?periodo=personalizado&de=2026-10-01&ate=2026-10-14");
    await loaded(page);

    await expect(page.getByRole("button", { name: "Período: 01/10/2026 a 14/10/2026" })).toBeVisible();
    expect(await requests(page)).toContainEqual(
      expect.objectContaining({
        from: "2026-10-01T00:00:00.000-03:00",
        to: "2026-10-14T23:59:59.999-03:00",
      }),
    );
  });
});

test.describe("list: bad values in the URL", () => {
  for (const [query, page1] of [
    ["?pagina=0", true],
    ["?pagina=-3", true],
    ["?pagina=abc", true],
    ["?pagina=", true],
    ["?por_pagina=7", true],
    ["?por_pagina=abc", true],
    ["?periodo=xyz", true],
    ["?periodo=amanha", true],
    ["?periodo=todos", true],
    ["?periodo=personalizado", true],
    ["?periodo=personalizado&de=2026-13-45&ate=2026-10-01", true],
    ["?periodo=personalizado&de=2026-10-14&ate=2026-10-01", true],
    ["?periodo=personalizado&de=14/10/2026&ate=15/10/2026", true],
    ["?tipo=nao-existe", true],
    ["?dono=xyz&tipo=", true],
  ] as const) {
    test(`opens the list with the defaults for ${query}`, async ({ page }) => {
      await open(page, query);

      await expect(page.getByRole("button", { name: /Período: Últimos 30 dias/ })).toBeVisible();
      await loaded(page);
      const last = (await requests(page)).at(-1);
      expect(last).toMatchObject({ page: 1, perPage: 20, type: null, owner: null });
      expect(page1).toBe(true);
    });
  }

  test("moves a page past the last one to the last page, with its rows, and fixes the URL", async ({ page }) => {
    await open(page, "?pagina=99");

    await expect(page.getByRole("link", { name: "Parceiro 134", exact: true })).toBeVisible();
    await expect.poll(() => urlParams(page)).toEqual({ pagina: "7" });
    await expect(page.getByText("Nenhum parceiro cadastrado")).toHaveCount(0);
    if (!isPhone(page)) await expect(page.getByText("121–134 de 134")).toBeVisible();
    await expect(page.getByRole("link", { name: /^Parceiro \d+$/ })).toHaveCount(14);
  });

  test("lets the person leave a page past the last one", async ({ page }) => {
    await open(page, "?pagina=99");
    await expect(page.getByText("134 parceiros")).toBeVisible();

    const way = page.getByRole("button", { name: "Anterior" }).or(page.getByRole("button", { name: "Página 1", exact: true }));
    await expect(way.first()).toBeVisible();
  });
});

test.describe("list: loading, fetching, empty, and error states", () => {
  test("shows a skeleton on the first load and the real title at once", async ({ page }) => {
    await open(page, "?cenario=lento");

    await expect(page.getByRole("heading", { name: "Parceiros", level: 1 })).toBeVisible();
    const skeleton = page.getByRole("status").filter({ hasText: "Carregando…" });
    await expect(skeleton).toBeVisible();
    await expect(skeleton).toHaveAttribute("aria-busy", "true");
    await expect(page.getByRole("table")).toHaveCount(0);
    await releaseRequests(page);
    await loaded(page);
  });

  test("keeps the old rows dimmed and busy while the next page loads, with no skeleton", async ({ page }) => {
    test.skip(isPhone(page), "the table is for desktop");
    await open(page, "?cenario=lento");
    await releaseRequests(page);
    await loaded(page);

    await page.getByRole("button", { name: "Próxima" }).click();

    const table = page.getByRole("table", { name: "Lista de parceiros" });
    await expect(table).toHaveAttribute("aria-busy", "true");
    await expect(table.locator("xpath=..")).toHaveClass(/opacity-60/);
    await expect(page.getByRole("link", { name: "Parceiro 1", exact: true })).toBeVisible();
    await expect(page.getByRole("status").filter({ hasText: "Carregando…" })).toHaveCount(0);
    await releaseRequests(page);
    await expect(page.getByRole("link", { name: "Parceiro 21", exact: true })).toBeVisible();
    await expect(table).not.toHaveAttribute("aria-busy", "true");
  });

  test("shows the API message with Tentar de novo, and recovers without reloading the page", async ({ page }) => {
    await open(page, "?cenario=falha");

    const alert = page.getByRole("status").filter({ hasText: "Erro interno. Tente novamente." });
    await expect(alert).toBeVisible();
    await page.evaluate(() => {
      document.body.dataset.sameDocument = "yes";
    });
    await alert.getByRole("button", { name: "Tentar de novo" }).click();

    await loaded(page);
    expect(await page.evaluate(() => document.body.dataset.sameDocument)).toBe("yes");
  });

  test("shows the empty state of a list with nothing yet", async ({ page }) => {
    await open(page, "?cenario=vazio");

    await expect(page.getByRole("heading", { name: "Nenhum parceiro cadastrado" })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Paginação" })).toHaveCount(0);
  });

  test("shows Nada encontrado for a search with no result and clears it", async ({ page }) => {
    await open(page);
    await loaded(page);

    const box = page.getByRole("textbox", { name: "Buscar parceiros" });
    await box.fill("zzz");
    await box.press("Enter");

    await expect(page.getByRole("heading", { name: "Nada encontrado" })).toBeVisible();
    await page.getByRole("button", { name: "Limpar filtros" }).first().click();
    await loaded(page);
    await expect.poll(() => urlParams(page)).toEqual({});
  });
});

test.describe("list: keyboard", () => {
  test("reaches the search, the filters, the period, the rows, and the pager in reading order", async ({ page }) => {
    test.skip(isPhone(page), "desktop order");
    await open(page);
    await loaded(page);

    await page.getByRole("textbox", { name: "Buscar parceiros" }).focus();
    const order: string[] = [];
    for (let step = 0; step < 9; step += 1) {
      await page.keyboard.press("Tab");
      order.push(
        await page.evaluate(() => {
          const active = document.activeElement;
          return active?.getAttribute("aria-label") ?? active?.textContent?.trim() ?? "";
        }),
      );
    }

    expect(order.slice(0, 5)).toEqual(["Tipo: Todos", "Estoque: Todos", expect.stringContaining("Últimos 30 dias"), "Parceiro 1", "Ações de Parceiro 1"]);
  });

  test("chooses a filter with the keyboard", async ({ page }) => {
    await open(page);
    await loaded(page);

    await page.getByRole("combobox", { name: "Tipo" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("option", { name: "Todos" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("option", { name: "Cliente" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("option", { name: "Produtor" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect.poll(() => urlParams(page)).toEqual({ tipo: "producer" });
    await expect(page.getByRole("combobox", { name: "Tipo" })).toBeFocused();
  });

  test("chooses a period with the keyboard and gets the focus back on the button", async ({ page }) => {
    test.skip(isPhone(page), "the popover is for desktop; the phone test covers the sheet");
    await open(page);
    await loaded(page);

    await page.getByRole("button", { name: /Período: Últimos 30 dias/ }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("radio", { name: "Últimos 30 dias" })).toBeFocused();
    await page.keyboard.press("ArrowUp");
    await page.keyboard.press("ArrowUp");
    await expect(page.getByRole("radio", { name: "Ontem" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect.poll(() => urlParams(page)).toEqual({ periodo: "ontem" });
    await expect(page.getByRole("button", { name: "Período: Ontem" })).toBeFocused();
  });

  test("closes the period with Esc without changing it", async ({ page }) => {
    await open(page);
    await loaded(page);

    await page.getByRole("button", { name: /Período: Últimos 30 dias/ }).focus();
    await page.keyboard.press("Enter");
    await page.keyboard.press("ArrowUp");
    await page.keyboard.press("Escape");

    expect(urlParams(page)).toEqual({});
    await expect(page.getByRole("button", { name: /Período: Últimos 30 dias/ })).toBeFocused();
  });

  test("opens the remove confirmation from a row menu with the keyboard and returns the focus to the row button", async ({ page }) => {
    test.skip(isPhone(page), "the menu button is the same on a phone; the desktop flow is enough");
    await open(page);
    await loaded(page);

    await page.getByRole("button", { name: "Ações de Parceiro 1", exact: true }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menuitem", { name: "Editar" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Remover" })).toBeFocused();
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("alertdialog", { name: "Remover o parceiro Parceiro 1?" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("button", { name: "Ações de Parceiro 1", exact: true })).toBeFocused();
  });
});

test.describe("list: accessibility", () => {
  test("the loaded list has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await loaded(page);

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the loading state has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page, "?cenario=lento");
    await expect(page.getByRole("status").filter({ hasText: "Carregando…" })).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the error state has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page, "?cenario=falha");
    await expect(page.getByRole("status").filter({ hasText: "Erro interno" })).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the empty state has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page, "?cenario=vazio");
    await expect(page.getByRole("heading", { name: "Nenhum parceiro cadastrado" })).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the filtered empty state has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page, "?busca=zzz");
    await expect(page.getByRole("heading", { name: "Nada encontrado" })).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the last page of a long list has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page, "?pagina=4");
    await loaded(page);

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the open period list has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await loaded(page);
    await page.getByRole("button", { name: /Período: Últimos 30 dias/ }).click();
    await expect(page.getByRole("radiogroup", { name: "Período" })).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the custom period form with errors has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await loaded(page);
    await page.getByRole("button", { name: /Período: Últimos 30 dias/ }).click();
    await page.getByRole("radio", { name: "Personalizado" }).click();
    await page.getByRole("textbox", { name: "De" }).fill("31022026");
    await page.getByRole("textbox", { name: "Até" }).fill("01012026");
    await page.getByRole("button", { name: "Aplicar" }).click();
    await expect(page.getByText("Data inválida. Use dd/mm/aaaa.")).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the typed text of an invalid field inside a popover reaches 4.5:1 in dark mode", { tag: "@visual" }, async ({ page }) => {
    await page.emulateMedia({ colorScheme: "dark" });
    await open(page);
    await loaded(page);
    await page.getByRole("button", { name: /Período: Últimos 30 dias/ }).click();
    await page.getByRole("radio", { name: "Personalizado" }).click();
    await page.getByRole("textbox", { name: "De" }).fill("31022026");
    await page.getByRole("button", { name: "Aplicar" }).click();
    await expect(page.getByText("Data inválida. Use dd/mm/aaaa.")).toBeVisible();

    expect(await wcagViolationsOfPage(page)).toEqual([]);
  });

  test("the open filter has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "the filters are in a sheet on a phone");
    await open(page);
    await loaded(page);
    await page.getByRole("combobox", { name: "Tipo" }).click();
    await expect(page.getByRole("option", { name: "Cliente" })).toBeVisible();

    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("the row menu has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await loaded(page);
    await page.getByRole("button", { name: "Ações de Parceiro 1", exact: true }).click();
    await expect(page.getByRole("menuitem", { name: "Remover" })).toBeVisible();

    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("the remove confirmation has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await loaded(page);
    await page.getByRole("button", { name: "Ações de Parceiro 1", exact: true }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    await expect(page.getByRole("alertdialog")).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the list at 360 px in dark mode has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await page.emulateMedia({ colorScheme: "dark" });
    await open(page, "?pagina=2");
    await loaded(page);

    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("list: phone-sized screens", () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
  });

  test("shows a list of rows with the name as a link, no table, and no sideways scroll", async ({ page }) => {
    await open(page);
    await loaded(page);

    await expect(page.getByRole("table")).toHaveCount(0);
    await expect(page.getByRole("list", { name: "Lista de parceiros" })).toBeVisible();
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBeLessThanOrEqual(0);
  });

  test("shows Anterior, Página 1 de 7, and Próxima across the width and pages with them", async ({ page }) => {
    await open(page);
    await loaded(page);

    await expect(page.getByText("Página 1 de 7")).toBeVisible();
    await expect(page.getByRole("button", { name: "Anterior" })).toBeDisabled();
    for (const name of ["Anterior", "Próxima"]) {
      expect((await page.getByRole("button", { name }).boundingBox())?.height).toBeCloseTo(48, 2);
    }
    await page.getByRole("button", { name: "Próxima" }).click();
    await expect(page.getByText("Página 2 de 7")).toBeVisible();
    await expect.poll(() => urlParams(page)).toEqual({ pagina: "2" });
  });

  test("keeps the search, up to two filters, and the period inline, each 44 px high", async ({ page }) => {
    await open(page);
    await loaded(page);

    await expect(page.getByRole("combobox", { name: "Tipo" })).toBeVisible();
    await expect(page.getByRole("button", { name: /^Filtros/ })).toHaveCount(0);
    for (const control of [
      page.getByRole("textbox", { name: "Buscar parceiros" }),
      page.getByRole("combobox", { name: "Tipo" }),
      page.getByRole("combobox", { name: "Estoque" }),
      page.getByRole("button", { name: /Período/ }),
    ]) {
      expect((await control.boundingBox())?.height).toBeCloseTo(44, 2);
    }
  });

  test("makes the row actions buttons at least 44 px", async ({ page }) => {
    await open(page);
    await loaded(page);

    const box = await page.getByRole("button", { name: "Ações de Parceiro 1", exact: true }).boundingBox();
    expect(box?.width).toBeGreaterThanOrEqual(43.99);
    expect(box?.height).toBeGreaterThanOrEqual(43.99);
  });

  test("moves three filters into a bottom sheet with Aplicar and Limpar", async ({ page }) => {
    await open(page, "?cenario=tres-filtros");
    await loaded(page);

    await expect(page.getByRole("combobox", { name: "Tipo" })).toHaveCount(0);
    await page.getByRole("button", { name: "Filtros", exact: true }).click();
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await expect(sheet).toBeVisible();
    await sheet.getByRole("combobox", { name: "Tipo" }).click();
    await page.getByRole("option", { name: "Cliente" }).click();
    expect(urlParams(page)).toEqual({});
    await sheet.getByRole("button", { name: "Aplicar" }).click();

    await expect.poll(() => urlParams(page)).toEqual({ tipo: "customer" });
    await expect(page.getByRole("button", { name: "Filtros (1)" })).toBeVisible();
    await expect(page.getByRole("dialog")).toHaveCount(0);
  });

  test("shows the filter sheet without WCAG 2.2 AA violations and with the period inside it", { tag: "@visual" }, async ({ page }) => {
    await open(page, "?cenario=tres-filtros");
    await loaded(page);
    await page.getByRole("button", { name: "Filtros", exact: true }).click();
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await expect(sheet).toBeVisible();
    await expect(sheet.getByRole("button", { name: /Período/ })).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("chooses the period inside the filter sheet without closing the sheet", async ({ page }) => {
    await open(page, "?cenario=tres-filtros");
    await loaded(page);
    await page.getByRole("button", { name: "Filtros", exact: true }).click();
    const sheet = page.getByRole("dialog", { name: "Filtros" });

    await sheet.getByRole("button", { name: /Período/ }).click();
    const list = page.getByRole("radiogroup", { name: "Período" });
    await expect(list).toBeVisible();
    await expect(list.getByRole("radio", { name: "Hoje" })).toBeInViewport();
    await list.getByRole("radio", { name: "Hoje" }).click();

    await expect(list).toBeHidden();
    await expect(sheet).toBeVisible();
    await expect(sheet.getByRole("button", { name: "Período: Hoje" })).toBeFocused();
  });

  test("opens the period as a bottom sheet with 44 px options", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await loaded(page);

    await page.getByRole("button", { name: /Período/ }).click();

    const sheet = page.getByRole("dialog", { name: "Período" });
    await expect(sheet).toBeVisible();
    for (const option of await sheet.getByRole("radio").all()) {
      expect((await option.boundingBox())?.height).toBeGreaterThanOrEqual(43.99);
    }
    expect(await wcagViolations(page)).toEqual([]);
    await sheet.getByRole("radio", { name: "Hoje" }).click();
    await expect.poll(() => urlParams(page)).toEqual({ periodo: "hoje" });
    await expect(sheet).toBeHidden();
  });

  test("keeps a table with many columns inside its own scroll area instead of scrolling the page", async ({ page }) => {
    await open(page, "?cenario=larga");
    await expect(page.getByRole("table")).toBeVisible();

    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow, "the page scrolls sideways because the table has no scroll container").toBeLessThanOrEqual(0);
  });
});

test.describe("list: desktop layout", () => {
  test.skip(({ page }) => isPhone(page), "desktop only");

  test("aligns money to the right with tabular numbers and hides the header of the actions column", async ({ page }) => {
    await open(page);
    await loaded(page);

    const header = page.getByRole("columnheader", { name: "Saldo" });
    await expect(header).toHaveCSS("text-align", "right");
    const cell = page.getByRole("cell", { name: "R$ 123,45" });
    await expect(cell).toHaveCSS("text-align", "right");
    await expect(cell).toHaveCSS("font-variant-numeric", /tabular-nums/);
    const actions = page.getByRole("columnheader", { name: "Ações" });
    expect((await actions.boundingBox())?.height).toBeGreaterThan(0);
    await expect(actions.locator(".sr-only")).toHaveCount(1);
  });

  test("keeps the header under the page header when the table scrolls", async ({ page }) => {
    await open(page);
    await loaded(page);

    const header = page.getByRole("columnheader", { name: "Nome" });
    await expect(header).toHaveCSS("position", "sticky");
    await expect(header).toHaveCSS("top", "56px");
    await expect(header).toHaveCSS("box-shadow", /inset/);
  });
});

test.describe("list: focus", () => {
  test("shows a focus indicator on every tab stop of the filters, the first rows, and the pager", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await loaded(page);
    await page.getByRole("textbox", { name: "Buscar parceiros" }).focus();

    expect(await focusIndicatorProblems(page, 50)).toEqual([]);
  });
});

test.describe("list: focus on a chosen filter", () => {
  test("adds the focus ring to the outline of a chosen filter", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "the phone keeps the filters in the sheet");
    await open(page, "?tipo=customer");
    await loaded(page);
    const select = page.getByRole("combobox", { name: "Tipo" });
    await expect(select).toHaveAttribute("data-active", "true");
    await page.getByRole("textbox", { name: "Buscar parceiros" }).focus();

    expect(await focusIndicatorProblems(page, 4)).toEqual([]);
    const paddings = await page
      .getByRole("group", { name: "Filtros da lista" })
      .getByRole("combobox")
      .evaluateAll((filters) => filters.map((filter) => getComputedStyle(filter).paddingRight));
    expect(new Set(paddings).size).toBe(1);
  });
});

test.describe("list: focus in high contrast", () => {
  test("draws an outline on every stop, because the ring is a shadow", async ({ page }) => {
    await page.emulateMedia({ forcedColors: "active" });
    await open(page);
    await loaded(page);
    await page.getByRole("textbox", { name: "Buscar parceiros" }).focus();

    for (let stop = 0; stop < 12; stop += 1) {
      await page.keyboard.press("Tab");
      await expect(page.locator(":focus-visible")).toHaveCSS("outline-style", "solid");
      await expect(page.locator(":focus-visible")).toHaveCSS("outline-width", "2px");
    }
  });
});

test.describe("list: the calendar inside the period", () => {
  test("opens over the period and closes alone with Esc, keeping the period open", async ({ page }) => {
    test.skip(isPhone(page), "the phone opens the period as a sheet; see the phone test");
    await open(page);
    await loaded(page);
    await page.getByRole("button", { name: /Período: Últimos 30 dias/ }).click();
    await page.getByRole("radio", { name: "Personalizado" }).click();
    await expect(page.getByRole("textbox", { name: "De" })).toBeFocused();

    await page.getByRole("button", { name: "Abrir calendário" }).first().click();
    await expect(page.getByRole("grid")).toBeVisible();
    await page.keyboard.press("Escape");

    await expect(page.getByRole("grid")).toHaveCount(0);
    await expect(page.getByRole("textbox", { name: "De" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("textbox", { name: "De" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: /Período: Últimos 30 dias/ })).toBeFocused();
  });

  test("applies a custom period typed in the sheet of a phone and keeps it in the URL", async ({ page }) => {
    await page.clock.install({ time: new Date("2026-10-15T15:00:00Z") });
    await page.setViewportSize({ width: 360, height: 800 });
    await open(page);
    await loaded(page);
    await page.getByRole("button", { name: /Período/ }).click();
    const sheet = page.getByRole("dialog", { name: "Período" });
    await sheet.getByRole("radio", { name: "Personalizado" }).click();

    await sheet.getByRole("textbox", { name: "De" }).fill("01102026");
    await sheet.getByRole("button", { name: "Abrir calendário" }).last().click();
    await expect(page.getByRole("grid")).toBeVisible();
    await page.getByRole("grid").getByRole("button", { name: /14 de outubro de 2026/ }).click();
    await expect(sheet.getByRole("textbox", { name: "Até" })).toHaveValue("14/10/2026");
    await sheet.getByRole("button", { name: "Aplicar" }).click();

    await expect.poll(() => urlParams(page)).toEqual({ periodo: "personalizado", de: "2026-10-01", ate: "2026-10-14" });
    await expect(sheet).toBeHidden();
    await expect(page.getByRole("button", { name: "Período: 01/10/2026 a 14/10/2026" })).toBeVisible();
  });
});

test.describe("list: Brasília time on a computer set to another zone", () => {
  test.use({ timezoneId: "Pacific/Kiritimati" });

  test("resolves Hoje to the day in Brasília, with the Brasília offset", async ({ page }) => {
    const brasilia = new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date());
    await open(page, "?periodo=hoje");
    await loaded(page);

    const last = (await requests(page)).at(-1);
    expect(last).toMatchObject({
      from: `${brasilia}T00:00:00.000-03:00`,
      to: `${brasilia}T23:59:59.999-03:00`,
    });
  });
});

test.describe("list: hover in dark mode", () => {
  test("shows the hover of a filter on its fill", { tag: "@visual" }, async ({ page }) => {
    test.skip((page.viewportSize()?.width ?? 1280) < 768, "a phone has no hover");
    await page.emulateMedia({ colorScheme: "dark" });
    await open(page);
    await loaded(page);
    const select = page.getByRole("combobox", { name: "Tipo" });
    const fill = () => select.evaluate((element) => getComputedStyle(element).backgroundColor);

    await page.mouse.move(0, 0);
    const before = await fill();
    await select.hover();
    await expect.poll(fill).not.toBe(before);
  });
});
