import { expect, test, type Page } from "@playwright/test";

import {
  ACCOUNT_ID,
  FREIGHT_ID,
  INPUT_PURCHASE_ID,
  PARTNER_ID,
  TITLE_ID,
  aCategory,
  aFreight,
  aTicket,
  aTitle,
  anAccount,
  anInputPurchase,
  someSettings,
} from "@/features/finance/test/factories";
import { aPartner, pageOf } from "@/test/factories";

import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const energy = aTitle();

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory() } }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: PARTNER_ID, name: "CPFL" })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: PARTNER_ID, name: "CPFL" }) } }),
    "GET /titles": () => ({
      status: 200,
      body: {
        data: [energy],
        meta: { page: 1, per_page: 20, total: 1, totals: { open_amount: 184_000, overdue_amount: 0 } },
      },
    }),
    "GET /titles/*": () => ({ status: 200, body: { data: energy } }),
    "GET /freights/*": () => ({ status: 200, body: { data: aFreight() } }),
    "GET /input-purchases/*": () => ({ status: 200, body: { data: anInputPurchase() } }),
    "GET /movements": () => ({ status: 200, body: pageOf([]) }),
    "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    "GET /tickets/*": () => ({ status: 200, body: { data: aTicket() } }),
    "GET /finance/settings": () => ({ status: 200, body: { data: someSettings() } }),
    "GET /withdrawals": () => ({ status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }),
    ...extra,
  };
}

async function open(page: Page, path: string) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers());
  await page.goto(path);
  await waitForHydration(page);
}

const TITLES: ReadonlyArray<readonly [string, string, string]> = [
  ["/financeiro/contas", "Contas e caixa", "Contas e caixa · SCVC Sistemas"],
  ["/financeiro/contas/nova", "Nova conta", "Nova conta · SCVC Sistemas"],
  [`/financeiro/contas/${ACCOUNT_ID}`, "Sicredi Principal", "Sicredi Principal · SCVC Sistemas"],
  ["/financeiro/lancamentos/novo", "Novo lançamento", "Novo lançamento · SCVC Sistemas"],
  ["/financeiro/categorias", "Categorias", "Categorias · SCVC Sistemas"],
  ["/financeiro/contas-a-pagar", "Contas a pagar", "Contas a pagar · SCVC Sistemas"],
  ["/financeiro/contas-a-receber", "Contas a receber", "Contas a receber · SCVC Sistemas"],
  [`/financeiro/contas-a-pagar/${TITLE_ID}`, "Energia de setembro", "Energia de setembro · SCVC Sistemas"],
  [`/financeiro/contas-a-pagar/${TITLE_ID}/editar`, "Energia de setembro", "Energia de setembro · SCVC Sistemas"],
  ["/financeiro/contas-a-pagar/nova", "Nova conta a pagar", "Nova conta a pagar · SCVC Sistemas"],
  ["/financeiro/contas-a-receber/nova", "Nova conta a receber", "Nova conta a receber · SCVC Sistemas"],
  ["/financeiro/compras-de-insumos", "Compras de insumos", "Compras de insumos · SCVC Sistemas"],
  [`/financeiro/compras-de-insumos/${INPUT_PURCHASE_ID}`, "Compra de insumos", "Compra de insumos · SCVC Sistemas"],
  ["/financeiro/compras-de-insumos/nova", "Registrar compra de insumos", "Registrar compra de insumos · SCVC Sistemas"],
  ["/financeiro/fretes", "Fretes", "Fretes · SCVC Sistemas"],
  [`/financeiro/fretes/${FREIGHT_ID}`, "Frete de Transp. Alfa", "Frete de Transp. Alfa · SCVC Sistemas"],
  ["/financeiro/fretes/novo", "Registrar frete", "Registrar frete · SCVC Sistemas"],
  ["/financeiro/resumo-por-categoria", "Resumo por categoria", "Resumo por categoria · SCVC Sistemas"],
  ["/financeiro/configuracoes", "Configurações do financeiro", "Configurações do financeiro · SCVC Sistemas"],
];

test.describe("Financeiro: the page title", () => {
  for (const [path, heading, documentTitle] of TITLES) {
    test(`names the tab and the h1 of ${path}`, async ({ page }) => {
      await open(page, path);

      await expect(page.getByRole("heading", { level: 1, name: heading })).toBeVisible();
      await expect(page).toHaveTitle(documentTitle);
    });
  }
});
