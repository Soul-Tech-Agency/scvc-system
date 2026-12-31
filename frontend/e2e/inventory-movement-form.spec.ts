import { expect, test, type Page } from "@playwright/test";

import { draftKey } from "@/lib/drafts";
import { aMovement, aProduct, aStockBalance, aUser, errorBody, pageOf } from "@/test/factories";

import { continueTo, seedDraft } from "./inventory-steps";
import { wcagViolations } from "./support/axe";
import {
  farm,
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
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
const DRAFT_KEY = draftKey(aUser().id, owner.id, "movimento");
const PRODUCT_STEP = "Produto e quantidade";

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /products": () => ({ status: 200, body: pageOf([diesel], 20) }),
    "GET /products/*": () => ({ status: 200, body: { data: diesel } }),
    "GET /stock-balances": () => ({ status: 200, body: pageOf([dieselBalance], 100) }),
    "GET /harvests": () => ({ status: 200, body: pageOf([]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    "GET /movements": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers(extra));
  await page.goto(path);
}

async function chooseDiesel(page: Page) {
  await page.getByRole("combobox", { name: "Produto", exact: true }).click();
  await page.getByRole("option", { name: /^Diesel S10/ }).click();
}

test.describe("Registrar movimento", () => {
  test("leads a farm from a fertilizer exit to the application form", async ({ page }) => {
    const urea = aProduct({ id: "u1", name: "Ureia", category: "fertilizer", subcategory: "urea", unit: "kilogram" });
    await storeActiveCompany(page, farm.id);
    await mockApi(
      page,
      handlers({
        ...signedIn({ companies: [{ ...farm, membership: owner.membership }] }),
        "GET /products": () => ({ status: 200, body: pageOf([urea], 20) }),
        "GET /products/*": () => ({ status: 200, body: { data: urea } }),
        "GET /stock-balances": () => ({ status: 200, body: pageOf([], 100) }),
      }),
    );
    await page.goto("/estoque/movimentos/novo?tipo=exit");

    await page.getByRole("combobox", { name: "Produto", exact: true }).click();
    await page.getByRole("option", { name: /^Ureia/ }).click();

    await expect(page.getByRole("status").filter({ hasText: "pela aplicação no talhão" })).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Usado na safra" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("link", { name: "Registrar aplicação" }).click();
    await expect(page).toHaveURL(/\/lavoura\/aplicacoes\/nova$/);
  });

  test("starts on the kind and walks the two steps of an exit, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/movimentos/novo");

    await expect(page).toHaveTitle("Registrar movimento · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 2, name: "Tipo" })).toBeVisible();
    await expect(page.getByText("Etapa 1 de 2", { exact: true })).toBeVisible();
    await expect(page.getByText("Escolha o tipo de movimento para continuar.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("radio", { name: "Saída" }).check();
    await expect(page.getByRole("radio", { name: "Saída" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await continueTo(page, PRODUCT_STEP);
    await expect(page.getByText("Etapa 2 de 2", { exact: true })).toBeVisible();
    await chooseDiesel(page);
    await expect(page.getByText("Disponível: 3.000 L")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("asks for the kind before leaving the first step", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/movimentos/novo");

    await page.getByRole("button", { name: "Continuar" }).click();

    await expect(page.getByText("Escolha o tipo de movimento.", { exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Tipo" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("registers an exit and goes back to the list", async ({ page }) => {
    let body: unknown = null;
    await open(page, "/estoque/movimentos/novo?tipo=exit", {
      "POST /movements": (request) => {
        body = request.postDataJSON();
        return { status: 201, body: { negative_balances: [], data: aMovement() } };
      },
    });

    await expect(page.getByRole("heading", { level: 2, name: PRODUCT_STEP })).toBeVisible();
    await chooseDiesel(page);
    await page.getByRole("textbox", { name: "Quantidade" }).fill("1200");
    await expect(page.getByText("Custo estimado: R$ 7.320,00 (custo médio de R$ 6,10 por L)")).toBeVisible();
    await page.getByRole("button", { name: "Registrar saída" }).click();

    await expect(page.getByText("Saída registrada.")).toBeVisible();
    await expect(page).toHaveURL(/\/estoque\/movimentos$/);
    expect(body).toEqual({
      kind: "exit",
      lines: [{ product_id: "d1", owner_id: null, harvest_id: null, quantity: 1_200_000 }],
    });
  });

  test("shows the errors of the form and of the API accessibly", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/movimentos/novo?tipo=loss", {
      "POST /movements": () => ({ status: 422, body: errorBody("insufficient_stock", "Saldo insuficiente.") }),
    });

    await page.getByRole("button", { name: "Registrar perda" }).click();
    await expect(page.getByText("Informe o motivo.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await chooseDiesel(page);
    await page.getByRole("textbox", { name: "Quantidade" }).fill("5000");
    await page.getByRole("textbox", { name: "Motivo" }).fill("Vazamento");
    await page.getByRole("button", { name: "Registrar perda" }).click();

    await expect(page.getByText("Saldo insuficiente.")).toBeVisible();
    await expect(page.getByText("Disponível: 3.000 L.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Quantidade" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows a missing record at the top with Atualizar listas", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/movimentos/novo?tipo=exit", {
      "POST /movements": () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") }),
    });

    await chooseDiesel(page);
    await page.getByRole("textbox", { name: "Quantidade" }).fill("1");
    await page.getByRole("button", { name: "Registrar saída" }).click();

    await expect(page.getByRole("alert").filter({ hasText: "Registro não encontrado." })).toBeFocused();
    await expect(page.getByRole("button", { name: "Atualizar listas" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the transfer in three steps, one side on each", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/movimentos/novo?tipo=transfer&produto=d1");

    await expect(page.getByText("Etapa 1 de 3", { exact: true })).toBeVisible();
    await page.getByRole("radio", { name: "Correção de dono ou safra" }).check();
    await expect(page.getByText("Você não tem outra companhia do mesmo dono.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await continueTo(page, PRODUCT_STEP);
    await expect(page.getByRole("group", { name: "De", exact: true })).toBeVisible();
    await expect(page.getByRole("group", { name: "Para", exact: true })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("textbox", { name: "Quantidade" }).fill("10");

    await continueTo(page, "Para onde");
    await expect(page.getByText("Etapa 3 de 3", { exact: true })).toBeVisible();
    await expect(page.getByRole("group", { name: "Para", exact: true })).toBeVisible();
    await expect(page.getByRole("group", { name: "De", exact: true })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("goes back a step with Voltar and keeps what was typed", async ({ page }) => {
    await open(page, "/estoque/movimentos/novo");

    await page.getByRole("radio", { name: "Saída" }).check();
    await continueTo(page, PRODUCT_STEP);
    await chooseDiesel(page);
    await page.getByRole("textbox", { name: "Quantidade" }).fill("12");
    await page.getByRole("button", { name: "Voltar" }).click();

    await expect(page.getByRole("heading", { level: 2, name: "Tipo" })).toBeVisible();
    await expect(page.getByRole("radio", { name: "Saída" })).toBeChecked();
    await continueTo(page, PRODUCT_STEP);
    await expect(page.getByRole("combobox", { name: "Produto", exact: true })).toHaveText(/Diesel S10/);
    await expect(page.getByRole("textbox", { name: "Quantidade" })).toHaveValue("12");
  });

  test("goes to the previous step with the browser's Back and leaves the form from the first step", async ({
    page,
  }) => {
    await open(page, "/estoque/movimentos/novo");

    await page.getByRole("radio", { name: "Saída" }).check();
    await continueTo(page, PRODUCT_STEP);
    await expect(page).toHaveURL(/\/estoque\/movimentos\/novo\?etapa=2$/);

    await page.goBack();
    await expect(page.getByRole("heading", { level: 2, name: "Tipo" })).toBeVisible();
    await expect(page).toHaveURL(/\/estoque\/movimentos\/novo$/);
  });
});

test.describe("Registrar movimento, the draft of this tab", () => {
  test("keeps the typed data in sessionStorage and never in localStorage", async ({ page }) => {
    await open(page, "/estoque/movimentos/novo");

    await page.getByRole("radio", { name: "Perda" }).check();
    await continueTo(page, PRODUCT_STEP);
    await page.getByRole("textbox", { name: "Motivo" }).fill("Vazamento no tanque");

    await expect
      .poll(() => page.evaluate((key) => window.sessionStorage.getItem(key), DRAFT_KEY))
      .toContain("Vazamento no tanque");
    expect(await page.evaluate((key) => window.localStorage.getItem(key), DRAFT_KEY)).toBeNull();
  });

  test("restores a draft on the step where the person was, tells so, and starts again on request", { tag: "@visual" }, async ({
    page,
  }) => {
    await seedDraft(page, DRAFT_KEY, {
      step: "produto",
      furthest: "produto",
      values: { kind: "loss", product: "d1", productCategory: "fuel", reason: "Vazamento no tanque" },
    });
    await open(page, "/estoque/movimentos/novo");

    await expect(page.getByRole("heading", { level: 2, name: PRODUCT_STEP })).toBeVisible();
    await expect(page.getByText("Recuperamos o que você digitou.", { exact: true })).toBeVisible();
    await expect(page.getByText(/^Guardado em \d{2}\/\d{2}\/\d{4} às \d{2}:\d{2}\.$/)).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Motivo" })).toHaveValue("Vazamento no tanque");
    await expect(page.getByRole("combobox", { name: "Produto", exact: true })).toHaveText(/Diesel S10/);
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("button", { name: "Começar de novo" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Começar de novo?" });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Começar de novo" }).click();

    await expect(page.getByRole("heading", { level: 2, name: "Tipo" })).toBeVisible();
    await expect(page.getByText("Recuperamos o que você digitou.", { exact: true })).toHaveCount(0);
    expect(await page.evaluate((key) => window.sessionStorage.getItem(key), DRAFT_KEY)).toBeNull();
  });

  test("lets the link's purpose win over an old draft", async ({ page }) => {
    await seedDraft(page, DRAFT_KEY, {
      step: "produto",
      furthest: "produto",
      values: { kind: "loss", product: "d1", productCategory: "fuel", reason: "Vazamento no tanque" },
    });
    await open(page, "/estoque/movimentos/novo?tipo=entry");

    await expect(page.getByRole("heading", { level: 2, name: PRODUCT_STEP })).toBeVisible();
    await expect(page.getByRole("button", { name: "Registrar entrada" })).toBeVisible();
    await expect(page.getByText("Recuperamos o que você digitou.", { exact: true })).toHaveCount(0);
  });

  test("throws the draft away with Cancelar and Descartar", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/movimentos/novo");

    await page.getByRole("radio", { name: "Perda" }).check();
    await expect
      .poll(() => page.evaluate((key) => window.sessionStorage.getItem(key), DRAFT_KEY))
      .not.toBeNull();
    await page.getByRole("button", { name: "Cancelar" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Descartar as alterações?" });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Descartar" }).click();

    await expect(page).toHaveURL(/\/estoque\/movimentos$/);
    expect(await page.evaluate((key) => window.sessionStorage.getItem(key), DRAFT_KEY)).toBeNull();
  });
});
