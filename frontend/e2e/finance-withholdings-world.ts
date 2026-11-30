import type { Page } from "@playwright/test";

import {
  HARVEST_ID,
  PARTNER_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  TITLE_ID,
  aPurchase,
  aTitle,
  anInstallment,
} from "@/features/finance/test/factories";
import type { components } from "@/lib/api/schema";
import { aPartner, errorBody, pageOf } from "@/test/factories";

import { SHORT, baseHandlers, expectAccessible, open as openWorld, worldOf, type World } from "./finance-commerce-world";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, storeActiveCompany, type Handlers } from "./support/mock-api";
import { sessionEndsOnUnauthorized } from "./support/session-ends";

type WithholdingTaxData = components["schemas"]["WithholdingTaxData"];
type WithheldAmountData = components["schemas"]["WithheldAmountData"];
type WithheldTotalData = components["schemas"]["WithheldTotalData"];
type ProducerWithholdingTaxData = components["schemas"]["ProducerWithholdingTaxData"];
type PurchaseData = ReturnType<typeof aPurchase>;

export const FUNRURAL_ID = "01960000-0000-7000-8000-0000000004a1";
export const PIS_ID = "01960000-0000-7000-8000-0000000004a2";
export const RECEITA_ID = "01960000-0000-7000-8000-0000000000c9";
export const MONTH_TITLE_ID = "01960000-0000-7000-8000-0000000004b1";
export const SECOND_PURCHASE_ID = "01960000-0000-7000-8000-0000000002e2";
export const NETWORK_TEXT = "Sem conexão com o servidor. Confira a internet e tente de novo.";

export { PARTNER_ID, PRODUCER_ID, PURCHASE_ID, TITLE_ID, anInstallment, expectAccessible, aTitle, errorBody, pageOf };

export function aTax(overrides: Partial<WithholdingTaxData> = {}): WithholdingTaxData {
  return {
    id: FUNRURAL_ID,
    name: "Funrural",
    rate: "1.63",
    withheld_by_default: true,
    active: true,
    payee_id: RECEITA_ID,
    payee_name: "Receita Federal",
    due_day: 20,
    due_day_adjustment: "previous_business_day",
    created_at: "2026-03-01T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function anInactiveTax(): WithholdingTaxData {
  return aTax({
    id: PIS_ID,
    name: "Imposto B",
    rate: "0.2",
    withheld_by_default: false,
    active: false,
    due_day: 10,
  });
}

export function aWithheld(overrides: Partial<WithheldAmountData> = {}): WithheldAmountData {
  return {
    purchase_id: PURCHASE_ID,
    purchased_on: "2026-03-10",
    producer_id: PRODUCER_ID,
    producer_name: "Pedro",
    product_id: "01960000-0000-7000-8000-0000000000d1",
    product_name: "Soja",
    gross_value: 3_000_000,
    tax_id: FUNRURAL_ID,
    tax_name: "Funrural",
    rate: "1.63",
    amount: 48_900,
    status: "withheld",
    title_id: MONTH_TITLE_ID,
    title_status: "open",
    competence: `${(overrides.purchased_on ?? "2026-03-10").slice(0, 7)}-01`,
    competence_pending: null,
    competence_pending_reason: null,
    competence_source: "purchased_on",
    due_on: overrides.title_id === null ? null : "2026-04-20",
    ...overrides,
  };
}

export function aRevertedWithheld(): WithheldAmountData {
  return aWithheld({
    purchase_id: SECOND_PURCHASE_ID,
    purchased_on: "2026-03-25",
    producer_name: "Luiz",
    product_name: "Milho",
    gross_value: 2_196_000,
    amount: 35_795,
    status: "reverted",
    title_status: "settled",
  });
}

export function someTotals(): WithheldTotalData[] {
  return [
    { tax_id: FUNRURAL_ID, name: "Funrural", amount: 84_695, reverted: 35_795 },
    { tax_id: PIS_ID, name: "Imposto B", amount: 6_000, reverted: 0 },
  ];
}

export function aProducerSetting(overrides: Partial<ProducerWithholdingTaxData> = {}): ProducerWithholdingTaxData {
  return {
    tax_id: FUNRURAL_ID,
    name: "Funrural",
    rate: "1.63",
    active: true,
    withheld_by_default: true,
    setting: null,
    withheld: true,
    ...overrides,
  };
}

export function pricedWithTax(overrides: Partial<PurchaseData> = {}): PurchaseData {
  return aPurchase({
    id: PURCHASE_ID,
    producer_id: PRODUCER_ID,
    producer_name: "Ana",
    product_name: "Soja",
    harvest_id: HARVEST_ID,
    purchased_on: "2026-03-10",
    value: 3_000_000,
    gross_value: 3_000_000,
    withheld_value: 48_900,
    net_value: 2_951_100,
    withholdings: [{ tax_id: FUNRURAL_ID, name: "Funrural", rate: "1.63", amount: 48_900, status: "withheld" }],
    title_id: TITLE_ID,
    title_description: "Compra de Soja em 10/03/2026",
    title_amount: 2_951_100,
    title_status: "open",
    title_overdue: false,
    title_next_due_on: "2026-03-10",
    title_installments_count: 1,
    title_has_settlements: false,
    ...overrides,
  });
}

export function withholdingHandlers({
  taxes = [aTax(), anInactiveTax()],
  rows = [aWithheld(), aRevertedWithheld()],
  totals = someTotals(),
  settings = [aProducerSetting(), aProducerSetting({ tax_id: PIS_ID, name: "Imposto B", rate: "0.2", active: false, withheld_by_default: false, withheld: false })],
}: {
  taxes?: WithholdingTaxData[];
  rows?: WithheldAmountData[];
  totals?: WithheldTotalData[];
  settings?: ProducerWithholdingTaxData[];
} = {}): Handlers {
  return {
    "GET /withholding-taxes": (request) => {
      const active = new URL(request.url()).searchParams.get("active");
      const data = active === null ? taxes : taxes.filter((tax) => String(tax.active) === active);
      return { status: 200, body: { data, meta: { page: 1, per_page: 100, total: data.length } } };
    },
    "GET /withholding-taxes/*": (_request, [taxId]) => {
      const tax = taxes.find((each) => each.id === taxId);
      return tax
        ? { status: 200, body: { data: tax } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
    },
    "GET /purchase-withholdings": (request) => {
      const query = new URL(request.url()).searchParams;
      const status = query.get("status");
      const data = status ? rows.filter((row) => row.status === status) : rows;
      return {
        status: 200,
        body: { data, meta: { page: 1, per_page: 20, total: data.length, totals: data.length > 0 ? totals : [] } },
      };
    },
    "GET /producer-withholdings/*": (_request, [producerId]) => ({
      status: 200,
      body: { data: { producer_id: producerId, producer_name: "Ana", taxes: settings } },
    }),
    "GET /partners": () => ({
      status: 200,
      body: pageOf([
        aPartner({ id: PRODUCER_ID, name: "Ana", types: ["producer"] }),
        aPartner({ id: RECEITA_ID, name: "Receita Federal", types: ["customer"] }),
      ]),
    }),
    "GET /partners/*": (_request, [partnerId]) => ({
      status: 200,
      body: { data: aPartner({ id: partnerId, name: partnerId === RECEITA_ID ? "Receita Federal" : "Ana", types: ["producer"] }) },
    }),
    "GET /titles": () => ({
      status: 200,
      body: { data: [], meta: { page: 1, per_page: 20, total: 0, totals: { open_amount: 0, overdue_amount: 0 } } },
    }),
    "GET /categories": () => ({ status: 200, body: pageOf([]) }),
    "GET /accounts": () => ({ status: 200, body: pageOf([]) }),
  };
}

export function severalParcelas() {
  return aTitle({
    id: TITLE_ID,
    amount: 2_951_100,
    installments: [
      anInstallment({ number: 1, due_on: "2026-04-10", amount: 1_475_550, open: 1_475_550 }),
      anInstallment({ number: 2, due_on: "2026-05-10", amount: 1_475_550, open: 1_475_550 }),
    ],
  });
}

export async function openWithholdings(
  page: Page,
  path: string,
  extra: Handlers = {},
  setup: Parameters<typeof withholdingHandlers>[0] = {},
): Promise<{ world: World; calls: string[] }> {
  return openWorld(page, path, SHORT, { ...withholdingHandlers(setup), ...extra });
}

export async function openWithholdingsWhereA401EndsTheSession(
  page: Page,
  path: string,
  extra: Handlers = {},
): Promise<void> {
  await storeActiveCompany(page, owner.id);
  await mockApi(
    page,
    sessionEndsOnUnauthorized(baseHandlers(worldOf(SHORT), { ...withholdingHandlers(), ...extra })),
  );
  await page.goto(path);
  await waitForHydration(page);
}
