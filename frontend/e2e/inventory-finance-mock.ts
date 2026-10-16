import { expect, type Page } from "@playwright/test";

import {
  aPurchase,
  aSale,
  aTitle,
  aTitleSummary,
  anInputPurchase,
  financeSettings,
} from "@/features/inventory/test/finance-factories";
import {
  aCompany,
  aMovement,
  aMovementLine,
  aPartner,
  aProduct,
  aStockBalance,
  pageOf,
} from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

export const soja = aProduct({ id: "p1" });
export const joao = aPartner({ id: "pj" });

const line = (overrides: Parameters<typeof aMovementLine>[0] = {}) =>
  aMovementLine({ company_id: owner.id, ...overrides });

export const purchaseMovement = aMovement({
  id: "m1",
  company_id: owner.id,
  origin_id: "pu1",
  lines: [
    line({ line: 1, owner_id: "pj", owner_name: "João da Silva", quantity: -12_000_000 }),
    line({ line: 2, quantity: 12_000_000 }),
  ],
});

export const saleMovement = aMovement({
  id: "m4",
  company_id: owner.id,
  origin: "manual",
  origin_id: null,
  transfer_purpose: "sale",
  lines: [
    line({ line: 1, quantity: -3_000_000 }),
    line({ line: 2, owner_id: "pj", owner_name: "João da Silva", quantity: 3_000_000 }),
  ],
});

export const inputMovement = aMovement({
  id: "m5",
  company_id: owner.id,
  kind: "entry",
  origin: "input_purchase",
  origin_id: "ip1",
  transfer_purpose: null,
  lines: [
    line({
      product_id: "u1",
      product_name: "Ureia 46%",
      category: "fertilizer",
      subcategory: "urea",
      unit: "kilogram",
      harvest_id: null,
      harvest_name: null,
      quantity: 5_000_000,
      cost: 1_100_000,
    }),
  ],
});

export const MOVEMENTS = { m1: purchaseMovement, m4: saleMovement, m5: inputMovement } as const;

export const settled = aTitleSummary({ title_has_settlements: true, title_status: "partial" });

export function reply(body: unknown, status = 200) {
  return { status, body };
}

export function financeHandlers(
  extra: Handlers = {},
  company: ReturnType<typeof aCompany> = owner,
): Handlers {
  return {
    ...signedIn({ companies: [company] }),
    "GET /movements/*": (_request, [id]) =>
      reply({ data: MOVEMENTS[id as keyof typeof MOVEMENTS] ?? purchaseMovement }),
    "GET /purchases/*": () => reply({ data: aPurchase(settled) }),
    "GET /input-purchases/*": () => reply({ data: anInputPurchase(settled) }),
    "GET /sales": () => reply(pageOf([aSale(settled)], 1)),
    "GET /titles/*": () => reply({ data: aTitle({ settled_amount: 10_980_000 }) }),
    "GET /finance/settings": () =>
      reply({ data: financeSettings({ withdrawal_markup_per_sack: 1_500 }) }),
    "GET /products": () => reply(pageOf([soja], 20)),
    "GET /products/*": () => reply({ data: soja }),
    "GET /stock-balances": () => reply(pageOf([aStockBalance({ company_id: owner.id })], 100)),
    "GET /harvests": () => reply(pageOf([])),
    "GET /partners": () => reply(pageOf([joao])),
    "GET /movements": () => reply(pageOf([purchaseMovement], 20)),
    ...extra,
  };
}

export async function openFinance(
  page: Page,
  path: string,
  extra: Handlers = {},
  { company = owner, wrap = (handlers: Handlers) => handlers }: {
    company?: ReturnType<typeof aCompany>;
    wrap?: (handlers: Handlers) => Handlers;
  } = {},
) {
  await storeActiveCompany(page, company.id);
  const calls = await mockApi(page, wrap(financeHandlers(extra, company)));
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

export async function expectAccessible(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}
