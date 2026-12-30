import { expect, test, type Locator, type Page } from "@playwright/test";

import { pageOf } from "@/test/factories";

import { waitForAnimations } from "./support/axe";
import { horizontalOverflow } from "./support/mock-api";
import {
  awaiting,
  expectAccessible,
  isDesktop,
  isPhone,
  isTablet,
  openAs,
  posted,
  rejected,
  reverted,
  skipped,
  weighing,
  widthOf,
} from "./weighing-mock";

async function box(locator: Locator) {
  await waitForAnimations(locator.page());
  const found = await locator.boundingBox();
  if (!found) throw new Error("The element has no box");
  return found;
}

async function noSidewaysScroll(page: Page) {
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Balanças at every width", () => {
  test("shows a table from 768 px and list items on a phone, the new button under the title on a phone", async ({ page }) => {
    await openAs(page, "/balanca/balancas");

    if (isPhone(page)) {
      const list = page.getByRole("list", { name: "Lista de balanças" });
      await expect(list).toBeVisible();
      await expect(page.getByRole("table", { name: "Lista de balanças" })).toHaveCount(0);
      await expect(list).toContainText("Responsável:");
      await expect(list).toContainText("Último ticket:");
      const title = await box(page.getByRole("heading", { level: 1, name: "Balanças" }));
      const create = await box(page.getByRole("link", { name: "Nova balança" }));
      expect(create.y).toBeGreaterThan(title.y);
      expect(create.height).toBeGreaterThanOrEqual(44 - 1);
    } else {
      const table = page.getByRole("table", { name: "Lista de balanças" });
      await expect(table).toBeVisible();
      for (const name of ["Nome", "Responsável", "Último ticket"]) {
        await expect(table.getByRole("columnheader", { name })).toBeVisible();
      }
    }
    await noSidewaysScroll(page);
  });

  test("gives every action button on a phone a touch target of 44 px", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await openAs(page, "/balanca/balancas");

    const menu = await box(page.getByRole("button", { name: "Ações de Balança da matriz" }));
    expect(menu.width).toBeGreaterThanOrEqual(43.5);
    expect(menu.height).toBeGreaterThanOrEqual(43.5);
  });

  test("keeps the register form in one column with the actions bar stuck to the bottom on a phone", async ({ page }) => {
    await openAs(page, "/balanca/balancas/nova");

    const name = page.getByRole("textbox", { name: "Nome" });
    const nameBox = await box(name);
    if (isPhone(page)) {
      expect(nameBox.height).toBeGreaterThanOrEqual(43.5);
      const bar = page.locator("[data-slot='form-actions']");
      expect(await bar.evaluate((element) => getComputedStyle(element).position)).toBe("sticky");
      expect(await bar.evaluate((element) => getComputedStyle(element).bottom)).toBe("0px");
      const submit = await box(page.getByRole("button", { name: "Cadastrar balança" }));
      const cancel = await box(page.getByRole("button", { name: "Cancelar" }));
      expect(Math.abs(submit.y - cancel.y)).toBeLessThanOrEqual(2);
    } else {
      expect(nameBox.width).toBeLessThanOrEqual(672);
    }
    await noSidewaysScroll(page);
  });

  test("wraps the identifier and gives 'Copiar' the full width below it on a phone", async ({ page }) => {
    await openAs(page, "/balanca/balancas/s1");

    const copy = page.getByRole("button", { name: "Copiar o identificador da balança" });
    await expect(copy).toBeVisible();
    if (isPhone(page)) {
      const identifier = await box(page.getByText("s1", { exact: true }));
      const button = await box(copy);
      expect(button.y).toBeGreaterThan(identifier.y);
      expect(button.width).toBeGreaterThan(300);
    }
    await noSidewaysScroll(page);
  });
});

test.describe("Tickets at every width", () => {
  test("shows list items on a phone, six cells on a tablet, and every column on a desktop", async ({ page }) => {
    await openAs(page, "/balanca/tickets");

    if (isPhone(page)) {
      const list = page.getByRole("list", { name: "Lista de tickets da balança" });
      await expect(list).toBeVisible();
      await expect(page.getByRole("table")).toHaveCount(0);
      const item = list.getByRole("listitem").first();
      await expect(item).toContainText("Líquido 18.000 kg");
      await expect(item).toContainText("No estoque");
      const code = await box(item.getByRole("link", { name: "48213" }));
      expect(code.height).toBeGreaterThanOrEqual(43.5);
    } else {
      const table = page.getByRole("table", { name: "Lista de tickets da balança" });
      await expect(table).toBeVisible();
      for (const name of ["Ticket", "Produto", "Líquido", "Situação"]) {
        await expect(table.getByRole("columnheader", { name, exact: true })).toBeVisible();
      }
      for (const name of ["Quando", "Produtor", "Placa", /^Final\b/]) {
        const header = table.getByRole("columnheader", { name, exact: true });
        if (isDesktop(page)) await expect(header).toBeVisible();
        else await expect(header).toBeHidden();
      }
      if (isTablet(page)) {
        const first = table.getByRole("row").nth(1);
        await expect(first).toContainText("14/10/2026 09:12");
        await expect(first).toContainText("João da Silva");
        await expect(first).toContainText("17.460 kg");
      }
    }
    await noSidewaysScroll(page);
  });

  test("keeps the search inline, the main filters in the bar and the rest in Mais filtros (a sheet on a phone)", async ({ page }) => {
    await openAs(page, "/balanca/tickets");

    await expect(page.getByRole("textbox", { name: "Buscar tickets" })).toBeVisible();
    const all = [
      "Situação: Todas",
      "Sentido: Todos",
      "Balança: Todas",
      "Produto: Todos",
      "Parceiro: Todos",
      "Pesagem avulsa: Todas",
      "Correção: Todos",
    ];
    if (isPhone(page)) {
      await expect(page.getByRole("combobox", { name: "Situação: Todas" })).toHaveCount(0);
      await page.getByRole("button", { name: "Filtros" }).click();
      const sheet = page.getByRole("dialog", { name: "Filtros" });
      await expect(sheet.getByRole("button", { name: /Período: Últimos 7 dias/ })).toBeVisible();
      for (const name of all) await expect(sheet.getByRole("combobox", { name })).toBeVisible();
      await expect(sheet.getByRole("button", { name: "Aplicar" })).toBeVisible();
      await expect(sheet.getByRole("button", { name: "Limpar" })).toBeVisible();
      await sheet.getByRole("combobox", { name: "Situação: Todas" }).click();
      await page.getByRole("option", { name: "Recusado pelo estoque" }).click();
      await sheet.getByRole("button", { name: "Aplicar" }).click();
      await expect(page.getByRole("button", { name: "Filtros (1)" })).toBeVisible();
    } else {
      await expect(page.getByRole("button", { name: /Período: Últimos 7 dias/ })).toBeVisible();
      for (const name of all.slice(0, 2)) await expect(page.getByRole("combobox", { name })).toBeVisible();
      for (const name of all.slice(2)) await expect(page.getByRole("combobox", { name })).toHaveCount(0);
      await page.getByRole("button", { name: /^Mais filtros/ }).click();
      for (const name of all.slice(2)) await expect(page.getByRole("combobox", { name })).toBeVisible();
    }
    await noSidewaysScroll(page);
  });

  test("stacks the attention strip's buttons at full width on a phone", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await openAs(page, "/balanca/tickets", weighing({
      "GET /tickets": (request) => {
        const query = new URL(request.url()).searchParams;
        return query.get("per_page") === "1"
          ? { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 2 } } }
          : { status: 200, body: { data: [posted, rejected], meta: { page: 1, per_page: 20, total: 87 } } };
      },
    }));

    const strip = page.getByRole("heading", { level: 2, name: "Tickets que precisam de você" });
    await expect(strip).toBeVisible();
    const buttons = page.getByRole("button", { name: "Ver tickets" });
    const first = await box(buttons.first());
    expect(first.height).toBeGreaterThanOrEqual(43.5);
    expect(first.width).toBeGreaterThan(250);
    await noSidewaysScroll(page);
  });

  test("shows the pager as 'Anterior / Página 1 de 5 / Próxima' on a phone", async ({ page }) => {
    await openAs(page, "/balanca/tickets", weighing({
      "GET /tickets": (request) => {
        const query = new URL(request.url()).searchParams;
        return query.get("per_page") === "1"
          ? { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }
          : { status: 200, body: { data: [posted, rejected], meta: { page: 1, per_page: 20, total: 87 } } };
      },
    }));

    if (isPhone(page)) {
      await expect(page.getByText("Página 1 de 5")).toBeVisible();
      await expect(page.getByRole("button", { name: "Ir para a próxima página" })).toBeVisible();
    } else {
      await expect(page.getByText("1–20 de 87")).toBeVisible();
    }
    await noSidewaysScroll(page);
  });

  test("keeps a long scale and product name from pushing the page sideways", async ({ page }) => {
    const long = "BALANÇA DA FILIAL DO PORTO DE SANTOS COM UM NOME MUITO MAIS LONGO DO QUE O ESPERADO PARA ESTA TELA";
    await openAs(page, "/balanca/tickets", weighing({
      "GET /tickets": (request) => {
        const query = new URL(request.url()).searchParams;
        return query.get("per_page") === "1"
          ? { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }
          : {
              status: 200,
              body: pageOf([{ ...posted, scale_name: long, product: { ...posted.product, name: long } }], 20),
            };
      },
    }));

    await expect(page.getByRole("link", { name: "48213" }).first()).toBeVisible();
    await noSidewaysScroll(page);
  });
});

test.describe("Um ticket at every width", () => {
  test("puts the status block first, with full-width 44 px buttons on a phone", async ({ page }) => {
    await openAs(page, `/balanca/tickets/${reverted.id}`);

    const block = page.getByRole("heading", { level: 2, name: "Situação no estoque: Lançamento desfeito" });
    await expect(block).toBeVisible();
    const title = await box(page.getByRole("heading", { level: 1, name: "Ticket 48209" }));
    const heading = await box(block);
    const facts = await box(page.getByRole("heading", { level: 2, name: "O ticket" }));
    expect(heading.y).toBeGreaterThan(title.y);
    expect(heading.y).toBeLessThan(facts.y);
    if (isPhone(page)) {
      const relaunch = await box(page.getByRole("button", { name: "Relançar no estoque" }));
      expect(relaunch.height).toBeGreaterThanOrEqual(43.5);
      expect(relaunch.width).toBeGreaterThan(250);
    }
    await noSidewaysScroll(page);
  });

  test("turns the tables into blocks on a phone and keeps them as tables from 768 px", async ({ page }) => {
    await openAs(page, `/balanca/tickets/${posted.id}`);

    await expect(page.getByRole("heading", { level: 1, name: "Ticket 48213" })).toBeVisible();
    if (isPhone(page)) {
      for (const name of ["Pesos do ticket", "Descontos do ticket", "Produto e participantes do ticket"]) {
        await expect(page.getByRole("list", { name })).toBeVisible();
        await expect(page.getByRole("table", { name })).toHaveCount(0);
      }
      const liquid = page.getByRole("list", { name: "Pesos do ticket" }).getByRole("listitem").nth(2);
      await expect(liquid).toContainText("Peso líquido");
      await expect(liquid).toContainText("18.000 kg");
      await expect(liquid).toContainText("300,00 sc");
    } else {
      for (const name of ["Pesos do ticket", "Descontos do ticket", "Produto e participantes do ticket"]) {
        await expect(page.getByRole("table", { name })).toBeVisible();
      }
    }
    await expect(page.getByRole("list", { name: "Histórico do ticket, da mais recente para a mais antiga" })).toBeVisible();
    await noSidewaysScroll(page);
  });

  test("puts 'Corrigir' and the menu side by side under the title on a phone", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await openAs(page, `/balanca/tickets/${posted.id}`);

    const title = await box(page.getByRole("heading", { level: 1, name: "Ticket 48213" }));
    const correct = await box(page.getByRole("link", { name: "Corrigir" }));
    const menu = await box(page.getByRole("button", { name: "Mais ações" }));
    expect(correct.y).toBeGreaterThan(title.y);
    expect(Math.abs(correct.y - menu.y)).toBeLessThanOrEqual(2);
    expect(correct.height).toBeGreaterThanOrEqual(43.5);
    expect(menu.height).toBeGreaterThanOrEqual(43.5);
  });

  test("shows a dialog from edge to edge with a stacked footer, the confirm on top, on a phone", async ({ page }) => {
    await openAs(page, `/balanca/tickets/${rejected.id}`);

    await page.getByRole("button", { name: "Relançar no estoque" }).click();
    const dialog = page.getByRole("dialog", { name: "Relançar o ticket 48210 no estoque?" });
    await expect(dialog).toBeVisible();
    const frame = await box(dialog);
    const confirm = await box(dialog.getByRole("button", { name: "Relançar no estoque" }));
    const cancel = await box(dialog.getByRole("button", { name: "Cancelar" }));
    if (isPhone(page)) {
      expect(Math.abs(frame.x)).toBeLessThanOrEqual(1);
      expect(Math.abs(widthOf(page) - frame.width)).toBeLessThanOrEqual(1);
      expect(confirm.y).toBeLessThan(cancel.y);
      expect(confirm.height).toBeGreaterThanOrEqual(43.5);
    } else {
      expect(Math.abs(confirm.y - cancel.y)).toBeLessThanOrEqual(2);
      expect(frame.width).toBeLessThanOrEqual(512 + 2);
    }
    await noSidewaysScroll(page);
  });

  test("keeps the avulsa dialog's reason at 44 px with a readable font on a phone", async ({ page }) => {
    await openAs(page, `/balanca/tickets/${skipped.id}`);

    await page.getByRole("button", { name: "Mais ações" }).click();
    await page.getByRole("menuitem", { name: "Desmarcar pesagem avulsa" }).click();
    const reason = page.getByRole("dialog").getByRole("textbox", { name: "Motivo da correção" });
    await expect(reason).toBeFocused();
    if (isPhone(page)) {
      expect((await box(reason)).height).toBeGreaterThanOrEqual(43.5);
      const size = await reason.evaluate((element) => Number.parseFloat(getComputedStyle(element).fontSize));
      expect(size).toBeGreaterThanOrEqual(16);
    }
    await noSidewaysScroll(page);
  });

  test("keeps the menu items at 44 px on a phone", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await openAs(page, `/balanca/tickets/${skipped.id}`);

    await page.getByRole("button", { name: "Mais ações" }).click();
    for (const item of await page.getByRole("menuitem").all()) {
      expect((await box(item)).height).toBeGreaterThanOrEqual(43.5);
    }
  });

  test("lists the missing links with full-width buttons on a phone", async ({ page }) => {
    await openAs(page, `/balanca/tickets/${awaiting.id}`);

    const product = page.getByRole("button", { name: "Vincular produto MILHO EM GRAO" });
    await expect(product).toBeVisible();
    if (isPhone(page)) {
      const one = await box(product);
      expect(one.height).toBeGreaterThanOrEqual(43.5);
      expect(one.width).toBeGreaterThan(250);
    }
    await noSidewaysScroll(page);
  });
});

test.describe("Corrigir ticket at every width", () => {
  test("keeps the form in one column on a phone with 44 px fields and the sticky bar", async ({ page }) => {
    await openAs(page, `/balanca/tickets/${reverted.id}/corrigir`);

    await expect(page.getByRole("heading", { level: 1, name: "Corrigir ticket 48209" })).toBeVisible();
    if (isPhone(page)) {
      for (const name of ["Código do ticket", "Peso bruto", "Tara", "Placa do cavalo (opcional)"]) {
        expect((await box(page.getByRole("textbox", { name }))).height).toBeGreaterThanOrEqual(43.5);
      }
      const gross = await box(page.getByRole("textbox", { name: "Peso bruto" }));
      const tare = await box(page.getByRole("textbox", { name: "Tara" }));
      expect(tare.y).toBeGreaterThan(gross.y);
      const bar = await box(page.locator("[data-slot='form-actions']"));
      expect(Math.abs(bar.y + bar.height - (page.viewportSize()?.height ?? 800))).toBeLessThanOrEqual(2);
      const topButton = page.getByRole("button", { name: "Salvar e relançar" }).first();
      await expect(topButton).toBeVisible();
      expect((await box(topButton)).height).toBeGreaterThanOrEqual(43.5);
    } else {
      const gross = await box(page.getByRole("textbox", { name: "Peso bruto" }));
      const tare = await box(page.getByRole("textbox", { name: "Tara" }));
      expect(Math.abs(gross.y - tare.y)).toBeLessThanOrEqual(2);
    }
    await noSidewaysScroll(page);
  });

  test("never lets the sticky bar hide the field that has the focus", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await openAs(page, `/balanca/tickets/${reverted.id}/corrigir`);

    const reason = page.getByRole("textbox", { name: "Motivo da correção" });
    await reason.focus();
    await page.keyboard.type("Texto");
    const field = await box(reason);
    const bar = await box(page.locator("[data-slot='form-actions']"));
    expect(field.y + field.height).toBeLessThanOrEqual(bar.y + 1);
  });

  test("shows 'Salvar e relançar' only under the title on a phone and only in the bar from 768 px", async ({ page }) => {
    await openAs(page, `/balanca/tickets/${rejected.id}/corrigir`);

    const buttons = page.getByRole("button", { name: "Salvar e relançar" });
    await expect(page.getByRole("heading", { level: 1, name: "Corrigir ticket 48210" })).toBeVisible();
    const visible = [];
    for (const button of await buttons.all()) if (await button.isVisible()) visible.push(button);
    expect(visible).toHaveLength(1);
    const place = await box(visible[0]);
    const bar = await box(page.locator("[data-slot='form-actions']"));
    if (isPhone(page)) expect(place.y).toBeLessThan(bar.y - 100);
    else expect(place.y).toBeGreaterThanOrEqual(bar.y - 2);
  });

  test("turns the discounts into blocks on a phone, the picker then the numbers in two columns", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await openAs(page, `/balanca/tickets/${rejected.id}/corrigir`);

    const picker = await box(page.getByRole("combobox", { name: "Desconto" }).first());
    const measured = await box(page.getByRole("textbox", { name: /^Medido/ }).first());
    const percentage = await box(page.getByRole("textbox", { name: /^Percentual/ }).first());
    const weight = await box(page.getByRole("textbox", { name: "Peso descontado" }).first());
    expect(measured.y).toBeGreaterThan(picker.y);
    expect(Math.abs(measured.y - percentage.y)).toBeLessThanOrEqual(2);
    expect(weight.y).toBeGreaterThan(measured.y);
    await noSidewaysScroll(page);
  });

  test("opens the product picker as a bottom sheet with the search at the top on a phone", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await openAs(page, `/balanca/tickets/${rejected.id}/corrigir`);

    await page.getByRole("combobox", { name: "Produto", exact: true }).click();
    const sheet = page.getByRole("dialog", { name: "Produto" });
    await expect(sheet).toBeVisible();
    const frame = await box(sheet);
    const viewport = page.viewportSize()?.height ?? 800;
    expect(frame.y + frame.height).toBeGreaterThanOrEqual(viewport - 2);
    await expect(sheet.getByRole("combobox", { name: "Buscar produto" })).toBeVisible();
  });
});

test.describe("Tickets table does not scroll the page sideways", () => {
  for (const width of [768, 1024, 1025, 1100, 1280]) {
    test(`keeps the tickets page inside the screen at ${width} px`, async ({ page }) => {
      test.skip(isPhone(page), "the phone shows list items, covered at 360 px elsewhere");
      await page.setViewportSize({ width, height: 900 });
      await openAs(page, "/balanca/tickets");

      await expect(page.getByRole("table", { name: "Lista de tickets da balança" })).toBeVisible();
      await noSidewaysScroll(page);
    });
  }
});

test.describe("Códigos da balança at every width", () => {
  test("shows list items on a phone and a table from 768 px, with the Balança column folded under 1024 px", async ({ page }) => {
    await openAs(page, "/balanca/codigos/participantes");

    if (isPhone(page)) {
      const list = page.getByRole("list", { name: "Códigos de participantes da balança" });
      await expect(list).toBeVisible();
      const button = await box(list.getByRole("button", { name: "Vincular o código 15, Magno" }).first());
      expect(button.height).toBeGreaterThanOrEqual(43.5);
      expect(button.width).toBeGreaterThan(200);
    } else {
      const table = page.getByRole("table", { name: "Códigos de participantes da balança" });
      await expect(table).toBeVisible();
      const header = table.getByRole("columnheader", { name: "Balança", exact: true });
      if (isDesktop(page)) await expect(header).toBeVisible();
      else await expect(header).toBeHidden();
    }
    await noSidewaysScroll(page);
  });

  test("keeps the tabs of the group inside the screen", async ({ page }) => {
    await openAs(page, "/balanca/codigos/produtos");

    const nav = page.getByRole("navigation", { name: "Códigos da balança" });
    await expect(nav.getByRole("link", { name: "Descontos" })).toBeVisible();
    for (const link of await nav.getByRole("link").all()) {
      expect((await box(link)).height).toBeGreaterThanOrEqual(isPhone(page) ? 43.5 : 39.5);
    }
    await noSidewaysScroll(page);
  });

  test("shows the discounts as list items on a phone", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/codigos/descontos");

    if (isPhone(page)) {
      await expect(page.getByRole("list", { name: "Códigos de descontos da balança" })).toContainText("código 1 · Balança da matriz");
    } else {
      await expect(page.getByRole("table", { name: "Códigos de descontos da balança" })).toBeVisible();
    }
    await expectAccessible(page);
  });

  test("shows the link dialog full width on a phone without pushing the page sideways", async ({ page }) => {
    await openAs(page, "/balanca/codigos/produtos");

    await page.getByRole("button", { name: "Vincular o código 3, MILHO EM GRAO" }).first().click();
    const dialog = page.getByRole("dialog", { name: "Vincular o produto «MILHO EM GRAO»" });
    await expect(dialog).toBeVisible();
    const frame = await box(dialog);
    if (isPhone(page)) {
      expect(Math.abs(frame.x)).toBeLessThanOrEqual(1);
      expect(Math.abs(widthOf(page) - frame.width)).toBeLessThanOrEqual(1);
      const confirm = await box(dialog.getByRole("button", { name: "Vincular" }));
      const cancel = await box(dialog.getByRole("button", { name: "Cancelar" }));
      expect(confirm.y).toBeLessThan(cancel.y);
    }
    await noSidewaysScroll(page);
  });
});
