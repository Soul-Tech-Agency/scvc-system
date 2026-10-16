import { expect, test, type Page } from "@playwright/test";

import { aMovement, aProduct, aStockBalance, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import {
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
  test("starts on the kind and shows the fields of an exit, accessible at every width", async ({ page }) => {
    await open(page, "/estoque/movimentos/novo");

    await expect(page).toHaveTitle("Registrar movimento · Management");
    await expect(page.getByText("Escolha o tipo de movimento para continuar.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("radio", { name: "Saída" }).check();
    await expect(page.getByRole("radio", { name: "Saída" })).toBeFocused();
    await chooseDiesel(page);
    await expect(page.getByText("Disponível: 3.000 L")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("registers an exit and goes back to the list", async ({ page }) => {
    let body: unknown = null;
    await open(page, "/estoque/movimentos/novo?tipo=exit", {
      "POST /movements": (request) => {
        body = request.postDataJSON();
        return { status: 201, body: { data: aMovement() } };
      },
    });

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

  test("shows the errors of the form and of the API accessibly", async ({ page }) => {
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

  test("shows a missing record at the top with Atualizar listas", async ({ page }) => {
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

  test("shows the transfer with its two sides", async ({ page }) => {
    await open(page, "/estoque/movimentos/novo?tipo=transfer");

    await page.getByRole("radio", { name: "Correção de dono ou safra" }).check();
    await expect(page.getByRole("group", { name: "De", exact: true })).toBeVisible();
    await expect(page.getByRole("group", { name: "Para", exact: true })).toBeVisible();
    await expect(page.getByText("Você não tem outra companhia do mesmo dono.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});
