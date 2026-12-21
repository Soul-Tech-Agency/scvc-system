import { expect, test, type Page } from "@playwright/test";

import { aHarvest, aMovement, aMovementLine, aProduct, aStockBalance, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const soja = aProduct({ id: "p1" });
const harvest = aHarvest({ id: "h1" });
const dieselBalance = aStockBalance({
  company_id: owner.id,
  product_id: "d1",
  product_name: "Diesel S10",
  category: "fuel",
  subcategory: "diesel_s10",
  unit: "liter",
  harvest_id: null,
  harvest_name: null,
  quantity: 3_000_000,
  value: 1_830_000,
  average_cost: 610,
});
const sojaBalance = aStockBalance({ company_id: owner.id });
const purchase = aMovement({
  id: "m1",
  company_id: owner.id,
  lines: [
    aMovementLine({ line: 1, company_id: owner.id, owner_id: "pj", owner_name: "João da Silva", quantity: -12_000_000 }),
    aMovementLine({ line: 2, company_id: owner.id, quantity: 12_000_000 }),
  ],
});

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /products": () => ({ status: 200, body: pageOf([diesel, soja], 20) }),
    "GET /products/*": () => ({ status: 200, body: { data: diesel } }),
    "GET /stock-balances": () => ({ status: 200, body: pageOf([sojaBalance, dieselBalance], 20) }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    "GET /movements": () => ({ status: 200, body: pageOf([purchase], 20) }),
    "GET /movements/*": () => ({ status: 200, body: { data: purchase } }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers(extra));
  await page.goto(path);
  await waitForHydration(page);
}

const width = (page: Page) => page.viewportSize()?.width ?? 1280;
const isPhone = (page: Page) => width(page) < 768;
const isTablet = (page: Page) => width(page) >= 768 && width(page) < 1024;

test.describe("Saldos at every width", () => {
  test("shows a table from 768 px and list rows on a phone, with no sideways scroll", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/saldos");

    if (isPhone(page)) {
      await expect(page.getByRole("list", { name: "Saldos de estoque" })).toBeVisible();
      await expect(page.getByRole("table", { name: "Saldos de estoque" })).toHaveCount(0);
      await expect(page.getByRole("list", { name: "Saldos de estoque" })).toContainText(
        "Valor R$ 18.300,00 · Custo médio R$ 6,10 / L",
      );
    } else {
      await expect(page.getByRole("table", { name: "Saldos de estoque" })).toBeVisible();
      await expect(page.getByRole("columnheader", { name: "Quantidade" })).toBeVisible();
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shares one cell for the value and the average cost between 768 and 1023 px", async ({ page }) => {
    test.skip(isPhone(page), "tablet and desktop only");
    await open(page, "/estoque/saldos");

    const combined = page.getByRole("columnheader", { name: "Valor e custo médio" });
    if (isTablet(page)) {
      await expect(combined).toBeVisible();
      await expect(page.getByRole("columnheader", { name: "Custo médio", exact: true })).toBeHidden();
    } else {
      await expect(combined).toBeHidden();
      await expect(page.getByRole("columnheader", { name: "Valor", exact: true })).toBeVisible();
      await expect(page.getByRole("columnheader", { name: "Custo médio", exact: true })).toBeVisible();
    }
  });

  test("puts the six filters, the switch included, in a sheet on a phone", { tag: "@visual" }, async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await open(page, "/estoque/saldos");

    await page.getByRole("button", { name: "Filtros" }).click();
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await expect(sheet).toBeVisible();
    await expect(sheet.getByRole("combobox", { name: "Produto: Todos" })).toBeVisible();
    await expect(sheet.getByRole("combobox", { name: "Dono: Todos" })).toBeVisible();
    await expect(sheet.getByRole("combobox", { name: "Safra: Todas" })).toBeVisible();
    await expect(sheet.getByRole("combobox", { name: "Categoria: Todas" })).toBeVisible();
    await expect(sheet.getByRole("combobox", { name: "Tipo: Todos" })).toBeVisible();
    await expect(sheet.getByRole("switch", { name: "Mostrar saldos zerados" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("Movimentos at every width", () => {
  test("keeps the primary button under the title on a phone and beside it from 768 px", async ({ page }) => {
    await open(page, "/estoque/movimentos");

    const heading = await page.getByRole("heading", { level: 1, name: "Movimentos" }).boundingBox();
    const button = await page.getByRole("link", { name: "Registrar movimento" }).first().boundingBox();
    expect(heading).not.toBeNull();
    expect(button).not.toBeNull();
    if (heading && button) {
      if (isPhone(page)) {
        expect(button.y).toBeGreaterThan(heading.y + heading.height - 1);
        expect(button.width).toBeGreaterThan(300);
      } else {
        expect(button.y).toBeLessThan(heading.y + 160);
        expect(button.x).toBeGreaterThan(heading.x + 100);
      }
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("moves Origem under Tipo between 768 and 1023 px and gives it a column from 1024 px", async ({ page }) => {
    test.skip(isPhone(page), "tablet and desktop only");
    await open(page, "/estoque/movimentos");

    const origin = page.getByRole("columnheader", { name: "Origem" });
    if (isTablet(page)) await expect(origin).toBeHidden();
    else await expect(origin).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("Registrar movimento at every width", () => {
  test("keeps every kind inside the screen, accessible", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/movimentos/novo");

    for (const kind of ["Entrada", "Saída", "Transferência", "Ajuste", "Perda"]) {
      await page.getByRole("radio", { name: kind }).check();
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    }
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows Voltar and the saving button as a bar on a phone, Cancelar in the header, and the second action in the content", async ({
    page,
  }) => {
    test.skip(!isPhone(page), "phone only");
    await open(page, "/estoque/movimentos/novo?tipo=exit");

    const another = page.getByRole("button", { name: "Registrar e adicionar outro" });
    await expect(another).toBeVisible();
    await expect(another).toHaveCount(1);
    const submit = await page.getByRole("button", { name: "Registrar saída" }).boundingBox();
    const anotherBox = await another.boundingBox();
    expect(submit && anotherBox && anotherBox.y + anotherBox.height <= submit.y).toBe(true);
    expect(anotherBox?.width ?? 0).toBeGreaterThan(300);
    expect(anotherBox?.height ?? 0).toBeGreaterThanOrEqual(43.5);

    const cancel = await page.getByRole("button", { name: "Cancelar" }).boundingBox();
    const product = await page.getByRole("combobox", { name: "Produto", exact: true }).boundingBox();
    expect(cancel && product && cancel.y < product.y).toBe(true);
    expect(cancel?.height ?? 0).toBeGreaterThanOrEqual(43.5);

    const back = await page.getByRole("button", { name: "Voltar" }).boundingBox();
    const viewportHeight = page.viewportSize()?.height ?? 800;
    expect(back && submit).toBeTruthy();
    if (back && submit) {
      expect(Math.abs(back.y - submit.y)).toBeLessThan(4);
      expect(back.x).toBeLessThan(submit.x);
      expect(submit.y + submit.height).toBeLessThanOrEqual(viewportHeight);
      expect(submit.height).toBeGreaterThanOrEqual(43.5);
      expect(back.height).toBeGreaterThanOrEqual(43.5);
    }
  });

  test("shows the progress as text and a bar on a phone and as a list of steps from 768 px", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/movimentos/novo");

    await expect(page.getByText("Etapa 1 de 2", { exact: true })).toBeVisible();
    const steps = page.getByRole("navigation", { name: "Etapas" });
    if (isPhone(page)) {
      await expect(steps).toBeHidden();
    } else {
      await expect(steps).toBeVisible();
      await expect(steps.getByRole("listitem")).toHaveCount(2);
      await expect(steps.locator("[aria-current='step']")).toContainText("Tipo");
    }
    const continueBox = await page.getByRole("button", { name: "Continuar" }).boundingBox();
    if (isPhone(page)) {
      expect(continueBox?.width ?? 0).toBeGreaterThan(300);
      expect(continueBox?.height ?? 0).toBeGreaterThanOrEqual(43.5);
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows Registrar e adicionar outro in the footer from 768 px", async ({ page }) => {
    test.skip(isPhone(page), "tablet and desktop only");
    await open(page, "/estoque/movimentos/novo?tipo=exit");

    const another = page.getByRole("button", { name: "Registrar e adicionar outro" });
    await expect(another).toBeVisible();
    await expect(another).toHaveCount(1);
    const submit = await page.getByRole("button", { name: "Registrar saída" }).boundingBox();
    const anotherBox = await another.boundingBox();
    expect(submit && anotherBox && Math.abs(submit.y - anotherBox.y) < 4).toBe(true);
  });

  test("gives De and Para a step each, inside the screen at every width", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/movimentos/novo?tipo=transfer&produto=d1");

    await page.getByRole("radio", { name: "Correção de dono ou safra" }).check();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.getByRole("button", { name: "Continuar" }).click();

    await expect(page.getByRole("group", { name: "De", exact: true })).toBeVisible();
    await expect(page.getByRole("group", { name: "Para", exact: true })).toHaveCount(0);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("textbox", { name: "Quantidade" }).fill("10");
    await page.getByRole("button", { name: "Continuar" }).click();

    await expect(page.getByRole("group", { name: "Para", exact: true })).toBeVisible();
    await expect(page.getByRole("button", { name: "Registrar transferência" })).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("opens the product picker as a bottom sheet on a phone with the search at the top", { tag: "@visual" }, async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await open(page, "/estoque/movimentos/novo?tipo=exit");

    await page.getByRole("combobox", { name: "Produto", exact: true }).click();

    const search = page.getByRole("combobox", { name: "Buscar produto" });
    await expect(search).toBeFocused();
    const box = await search.boundingBox();
    const viewportHeight = page.viewportSize()?.height ?? 800;
    expect(box && box.y > viewportHeight * 0.2).toBe(true);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("gives the quantity the right keyboard for its unit on a phone", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await open(page, "/estoque/movimentos/novo?tipo=exit&produto=d1");

    await expect(page.getByRole("textbox", { name: "Quantidade" })).toHaveAttribute("inputmode", "decimal");
  });

  test("has touch targets of 44 px for Usar tudo and Mais detalhes on a phone", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await open(page, "/estoque/movimentos/novo?tipo=exit&produto=d1");

    await expect(page.getByText("Disponível: 3.000 L")).toBeVisible();
    for (const name of ["Usar tudo", /Mais detalhes/]) {
      const box = await page.getByRole("button", { name }).boundingBox();
      expect(box?.height ?? 0).toBeGreaterThanOrEqual(43.5);
    }
  });
});

test.describe("Um movimento at every width", () => {
  test("shows the lines as a table from 768 px and as blocks on a phone, with Estornar full width", { tag: "@visual" }, async ({
    page,
  }) => {
    await open(page, "/estoque/movimentos/m1");

    if (isPhone(page)) {
      await expect(page.getByRole("list", { name: "Linhas do movimento" })).toBeVisible();
      const button = await page.getByRole("button", { name: "Estornar" }).boundingBox();
      expect(button?.width ?? 0).toBeGreaterThan(300);
    } else {
      await expect(page.getByRole("table", { name: "Linhas do movimento" })).toBeVisible();
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the estorno dialog inside the screen with the confirm button first on a phone", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await open(page, "/estoque/movimentos/m1");

    await page.getByRole("button", { name: "Estornar" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Estornar a compra de Soja?" });
    await expect(dialog).toBeVisible();
    const box = await dialog.boundingBox();
    expect(box && box.x >= 0 && box.x + box.width <= (page.viewportSize()?.width ?? 360)).toBe(true);
    const confirm = await dialog.getByRole("button", { name: "Estornar" }).boundingBox();
    const cancel = await dialog.getByRole("button", { name: "Cancelar" }).boundingBox();
    expect(confirm && cancel && confirm.y < cancel.y).toBe(true);
  });
});

test.describe("Safras and custos at every width", () => {
  test("keeps the harvest costs readable with the total twice", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/safras/h1/custos", {
      "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
      "GET /harvests/*/costs": () => ({
        status: 200,
        body: {
          data: {
            harvest_id: "h1",
            items: [
              {
                product_id: "d1",
                product_name: "Diesel S10",
                category: "fuel",
                subcategory: "diesel_s10",
                unit: "liter",
                quantity: 1_200_000,
                cost: 732_000,
              },
            ],
            total: 732_000,
          },
        },
      }),
    });

    await expect(page.getByText("Total gasto em insumos")).toBeVisible();
    await expect(page.getByText("R$ 7.320,00")).toHaveCount(3);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});
