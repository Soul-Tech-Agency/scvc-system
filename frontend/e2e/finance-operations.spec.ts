import { expect, test, type Page } from "@playwright/test";

import {
  CARRIER_ID,
  DIESEL_ID,
  FREIGHT_ID,
  INPUT_PURCHASE_ID,
  PARTNER_ID,
  TICKET_ID,
  aCategory,
  aFreight,
  aTicket,
  anAccount,
  anInputPurchase,
  someSettings,
} from "@/features/finance/test/factories";
import { aMovement, aMovementLine, aPartner, aProduct, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const posto = aPartner({ id: PARTNER_ID, name: "Posto Boa Estrada", types: ["customer"] });
const alfa = aPartner({ id: CARRIER_ID, name: "Transp. Alfa", types: ["carrier"] });
const diesel = aProduct({ id: DIESEL_ID, name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const purchase = anInputPurchase();
const entry = aMovement({
  id: "01960000-0000-7000-8000-000000000301",
  kind: "entry",
  origin: "input_purchase",
  origin_id: INPUT_PURCHASE_ID,
  transfer_purpose: null,
  lines: [aMovementLine({ product_name: "Diesel S10", quantity: 2_000_000 })],
});
const informed = aFreight({
  id: "01960000-0000-7000-8000-0000000001c2",
  carrier_name: "Transp. Beta",
  ticket_id: null,
  ticket_scale_code: null,
  terms: "fob",
  company_pays: false,
  payment: null,
  informed_value: 320_000,
  title_id: null,
  title_has_settlements: null,
});

function operations(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /finance/settings": () => ({ status: 200, body: { data: someSettings() } }),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory({ name: "Combustível" })]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([posto, alfa]) }),
    "GET /partners/*": (_request, [id]) => ({ status: 200, body: { data: id === CARRIER_ID ? alfa : posto } }),
    "GET /products": () => ({ status: 200, body: pageOf([diesel, aProduct()]) }),
    "GET /input-purchases": () => ({ status: 200, body: pageOf([purchase], 20) }),
    "GET /input-purchases/*": () => ({ status: 200, body: { data: purchase } }),
    "GET /movements": () => ({ status: 200, body: pageOf([entry]) }),
    "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    "GET /freights": () => ({ status: 200, body: pageOf([aFreight(), informed], 20) }),
    "GET /freights/*": () => ({ status: 200, body: { data: aFreight() } }),
    "GET /tickets": (request) => {
      const code = new URL(request.url()).searchParams.get("scale_code");
      return { status: 200, body: pageOf(code === "48213" ? [aTicket()] : [], 20) };
    },
    "GET /tickets/*": () => ({ status: 200, body: { data: aTicket() } }),
    ...extra,
  };
}

async function openAs(page: Page, path: string, handlers: Handlers = operations()) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers);
  await page.goto(path);
}

async function expectAccessible(page: Page) {
  await page.mouse.move(0, 0);
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Compras de insumos", () => {
  test("lists the purchases and opens one with its status block", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/financeiro/compras-de-insumos");
    await expect(page).toHaveTitle("Compras de insumos · SCVC Sistemas");
    await expect(page.getByText("1 compra", { exact: true })).toBeVisible();
    await expect(page.getByRole("link", { name: "Posto Boa Estrada" }).first()).toBeVisible();
    await expectAccessible(page);

    await page.goto(`/financeiro/compras-de-insumos/${INPUT_PURCHASE_ID}`);
    await expect(page.getByRole("heading", { level: 1, name: "Compra de insumos" })).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Situação: Registrada" })).toBeVisible();
    await expect(page.getByText("R$ 6,00 / L").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Estornar compra" }).click();
    await expect(page.getByRole("alertdialog", { name: "Estornar a compra de insumos?" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("registers the supplier's nota", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      "/financeiro/compras-de-insumos/nova",
      operations({
        "POST /input-purchases": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: purchase } };
        },
      }),
    );
    await expect(page.getByRole("heading", { level: 1, name: "Registrar compra de insumos" })).toBeVisible();
    await page.getByRole("button", { name: "Registrar compra de insumos" }).click();
    await expect(page.getByText("Corrija os campos marcados para continuar.")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("combobox", { name: "Fornecedor" }).click();
    await page.getByRole("option", { name: /^Posto Boa Estrada/ }).click();
    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: "Combustível" }).click();
    await page.getByRole("combobox", { name: "Produto do item 1" }).click();
    await page.getByRole("option", { name: /^Diesel S10/ }).click();
    await page.getByRole("textbox", { name: "Quantidade do item 1" }).fill("2000");
    await page.getByRole("textbox", { name: "Custo total do item 1" }).fill("12.000,00");
    await expect(page.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("12.000,00");
    await page.getByRole("button", { name: "Registrar compra de insumos" }).click();
    await expect(page.getByText("Compra de insumos registrada.")).toBeVisible();
    expect(body).toMatchObject({
      supplier_id: PARTNER_ID,
      items: [{ product_id: DIESEL_ID, quantity: 2_000_000, cost: 1_200_000 }],
      installments: [{ amount: 1_200_000 }],
    });
  });
});

test.describe("Fretes", () => {
  test("lists the freights and opens one to edit", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/financeiro/fretes");
    await expect(page).toHaveTitle("Fretes · SCVC Sistemas");
    await expect(page.getByText("2 fretes")).toBeVisible();
    await expect(page.getByText("A companhia paga").first()).toBeVisible();
    await expectAccessible(page);

    await page.goto(`/financeiro/fretes/${FREIGHT_ID}`);
    await expect(page.getByRole("heading", { level: 1, name: "Frete de Transp. Alfa" })).toBeVisible();
    await expect(page.getByText("Para mudar quem paga, remova este frete e registre outro.")).toBeVisible();
    await expectAccessible(page);
  });

  test("registers a freight from its ticket", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      "/financeiro/fretes/novo",
      operations({
        "POST /freights": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: aFreight() } };
        },
      }),
    );
    await expect(page.getByRole("heading", { level: 1, name: "Registrar frete" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Código do ticket" })).toBeFocused();
    await page.getByRole("textbox", { name: "Código do ticket" }).fill("48213");
    await page.getByRole("button", { name: "Buscar" }).click();
    await expect(page.getByText("Ticket 48213 · Saída · Soja · 18.000 kg líquidos · 14/10/2026")).toBeVisible();
    await page.getByText("CIF", { exact: true }).click();
    await expect(page.getByText("A companhia paga este frete: é uma saída com CIF.")).toBeVisible();
    await page.getByRole("combobox", { name: "Forma de cobrança" }).click();
    await page.getByRole("option", { name: "Por tonelada" }).click();
    await expect(page.getByRole("textbox", { name: "Toneladas" })).toHaveValue("18,000");
    await page.getByRole("textbox", { name: "Valor por tonelada" }).fill("300,00");
    await page.getByRole("textbox", { name: "Vencimento da conta a pagar" }).fill("20/11/2026");
    await expect(page.getByText("Valor do frete: R$ 5.400,00").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Registrar frete" }).click();
    await expect(page.getByText("Frete registrado.")).toBeVisible();
    expect(body).toMatchObject({
      ticket_id: TICKET_ID,
      carrier_id: CARRIER_ID,
      terms: "cif",
      payment: { method: "per_ton", rate: 30_000, due_on: "2026-11-20", measure: "18" },
    });
  });
});
