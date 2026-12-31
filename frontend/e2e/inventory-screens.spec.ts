import { expect, test, type Page } from "@playwright/test";

import {
  aHarvest,
  aMovement,
  aMovementLine,
  aProduct,
  aStockBalance,
  errorBody,
  pageOf,
} from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForContent } from "./support/loading";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const soja = aProduct({ id: "p1" });
const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const harvest = aHarvest({ id: "h1" });
const line = (overrides: Parameters<typeof aMovementLine>[0] = {}) =>
  aMovementLine({ company_id: owner.id, ...overrides });
const purchase = aMovement({
  id: "m1",
  company_id: owner.id,
  lines: [
    line({ line: 1, owner_id: "pj", owner_name: "João da Silva", quantity: -12_000_000 }),
    line({ line: 2, quantity: 12_000_000 }),
  ],
});
const dieselExit = aMovement({
  id: "m2",
  company_id: owner.id,
  kind: "exit",
  origin: "manual",
  origin_id: null,
  transfer_purpose: null,
  used_in_harvest_id: "h1",
  used_in_harvest_name: "Soja 2025/26",
  lines: [
    line({
      product_id: "d1",
      product_name: "Diesel S10",
      category: "fuel",
      subcategory: "diesel_s10",
      unit: "liter",
      harvest_id: null,
      harvest_name: null,
      quantity: -1_200_000,
      cost: -732_000,
    }),
  ],
});
const balances = [
  aStockBalance({ company_id: owner.id, owner_id: "pj", owner_name: "João da Silva" }),
  aStockBalance({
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
  }),
];

function stock(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /stock-balances": () => ({ status: 200, body: pageOf(balances, 20) }),
    "GET /movements": () => ({ status: 200, body: pageOf([purchase, dieselExit], 20) }),
    "GET /movements/*": (_request, [id]) => ({
      status: 200,
      body: { data: id === "m2" ? dieselExit : purchase },
    }),
    "GET /products": () => ({ status: 200, body: pageOf([soja, diesel], 20) }),
    "GET /products/*": (_request, [id]) => ({ status: 200, body: { data: id === "d1" ? diesel : soja } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest], 20) }),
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
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  };
}

async function openAs(page: Page, path: string, handlers: Handlers = stock()) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  return calls;
}

async function expectAccessible(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Saldos", () => {
  test("shows the balances with sacas, value, and average cost, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/estoque/saldos");

    await expect(page).toHaveTitle("Saldos · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 1, name: "Saldos" })).toBeVisible();
    await expect(page.getByText("208,33 sc").first()).toBeVisible();
    await expect(page.getByText("R$ 6,10 / L").locator("visible=true").first()).toBeVisible();
    await expectAccessible(page);
  });

  test("shows the empty state", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/estoque/saldos", stock({ "GET /stock-balances": () => ({ status: 200, body: pageOf([]) }) }));

    await expect(page.getByRole("heading", { name: "Nenhum saldo ainda" })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Movimentos", () => {
  test("lists the movements and opens one", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/estoque/movimentos");

    await expect(page).toHaveTitle("Movimentos · SCVC Sistemas");
    await expect(page.getByText("João da Silva → Estoque da companhia").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("link", { name: "Diesel S10" }).first().click();
    await expect(page.getByRole("heading", { level: 1, name: "Saída de Diesel S10" })).toBeVisible();
    await expect(page).toHaveTitle("Saída de Diesel S10 · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 2, name: "Como corrigir" })).toBeVisible();
    await expectAccessible(page);
  });

  test("reverses a purchase from its page, with the dialog accessible", { tag: "@visual" }, async ({ page }) => {
    let reversed = false;
    await openAs(
      page,
      "/estoque/movimentos/m1",
      stock({
        "GET /movements/*": () => ({
          status: 200,
          body: { data: reversed ? { ...purchase, reversed_by_id: "m9" } : purchase },
        }),
        "POST /movements/*/reverse": () => {
          reversed = true;
          return { status: 200, body: { data: { ...purchase, reversed_by_id: "m9" } } };
        },
      }),
    );

    await page.getByRole("button", { name: "Estornar" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Estornar a compra de Soja?" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);

    await dialog.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada por engano");
    await dialog.getByRole("button", { name: "Estornar" }).click();
    await expect(page.getByText("Compra estornada.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver o estorno" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Estornar" })).toHaveCount(0);
  });

  test("shows the not-found state for a movement of no line of the company", { tag: "@visual" }, async ({ page }) => {
    await openAs(
      page,
      "/estoque/movimentos/x",
      stock({ "GET /movements/*": () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") }) }),
    );

    await expect(page.getByRole("heading", { name: "Registro não encontrado" })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Produtos", () => {
  test("lists the products and opens the removal dialog", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/estoque/produtos");

    await expect(page).toHaveTitle("Produtos · SCVC Sistemas");
    await expect(page.getByRole("link", { name: "Diesel S10" }).first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Ações de Diesel S10" }).first().click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    await expect(page.getByRole("alertdialog", { name: "Remover o produto Diesel S10?" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("registers a product with the suggested name", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      "/estoque/produtos/novo",
      stock({
        "POST /products": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: diesel } };
        },
      }),
    );

    await expect(page.getByRole("heading", { level: 1, name: "Novo produto" })).toBeVisible();
    await page.getByRole("button", { name: "Cadastrar produto" }).click();
    await expect(page.getByText("Escolha a categoria.")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: "Combustíveis" }).click();
    await page.getByRole("combobox", { name: "Combustível" }).click();
    await page.getByRole("option", { name: "Diesel S10" }).click();
    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("Diesel S10");
    await page.getByRole("button", { name: "Cadastrar produto" }).click();

    await expect(page.getByText("Produto cadastrado.")).toBeVisible();
    expect(body).toEqual({ name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
  });

  test("edits the name of a product", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/estoque/produtos/d1");

    await expect(page.getByRole("heading", { level: 1, name: "Diesel S10" })).toBeVisible();
    await expect(page.getByText("Categoria, tipo e unidade não podem ser alterados.")).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Safras", () => {
  test("lists the harvests, opens one, and its costs", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await openAs(page, "/estoque/safras");
    await waitForContent(page);

    await expect(page).toHaveTitle("Safras · SCVC Sistemas");
    await expect(page.getByRole("link", { name: "Soja 2025/26" }).first()).toBeVisible();
    await expectAccessible(page);

    await page.goto("/estoque/safras/h1");
    await waitForContent(page);
    await expect(page.getByRole("heading", { level: 1, name: "Soja 2025/26" })).toBeVisible();
    await expectAccessible(page);

    await page.goto("/estoque/safras/h1/custos");
    await waitForContent(page);
    await expect(page.getByRole("heading", { level: 1, name: "Custos da safra Soja 2025/26" })).toBeVisible();
    await expect(page).toHaveTitle("Custos da safra Soja 2025/26 · SCVC Sistemas");
    await expect(page.getByText("R$ 7.320,00").first()).toBeVisible();
    await expectAccessible(page);
  });

  test("shows an overlap under the dates of a new harvest", { tag: "@visual" }, async ({ page }) => {
    await openAs(
      page,
      "/estoque/safras/nova",
      stock({
        "POST /harvests": () => ({
          status: 422,
          body: errorBody("harvest_overlap", "O período se sobrepõe ao da safra Soja 2024/25, da mesma cultura."),
        }),
      }),
    );

    await page.getByRole("combobox", { name: "Cultura" }).click();
    await page.getByRole("option", { name: "Soja", exact: true }).click();
    await page.getByRole("textbox", { name: "Início" }).fill("01092024");
    await page.getByRole("textbox", { name: "Fim" }).fill("30042025");
    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("Soja 2024/25");
    await page.getByRole("button", { name: "Cadastrar safra" }).click();

    await expect(page.getByText("O período se sobrepõe ao da safra Soja 2024/25, da mesma cultura.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Início" })).toBeFocused();
    await expectAccessible(page);
  });
});
