import { expect, type Locator, type Page } from "@playwright/test";

import { aFiscalProfile } from "@/features/fiscal/test/factories";
import {
  BOARD_PRICE_ID,
  BUYER_ID,
  CONTRACT_ID,
  FIXATION_ID,
  HARVEST_ID,
  LINK_ID,
  MOVEMENT_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  SALE_CONTRACT_ID,
  SALE_ID,
  SOY_ID,
  TICKET_ID,
  TITLE_ID,
  WITHDRAWAL_ID,
  aBoardPrice,
  aCompanyWithdrawal,
  aContract,
  aContractLink,
  aFixation,
  aLinkedContract,
  aPurchase,
  aSale,
  aSaleContract,
  aTicket,
  aWithdrawal,
  sacks,
  someSettings,
} from "@/features/finance/test/factories";
import { aCompany, aHarvest, aPartner, aProduct, aStockBalance, anInvoice, anInvoicePreview, errorBody, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForContent } from "./support/loading";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handler,
  type Handlers,
} from "./support/mock-api";

export const COMPANY = "Cooperativa Agropecuária dos Produtores Rurais de Marília";
export const UNBROKEN = "Sojaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const SPACED = "Entrega na unidade de cima, portão dois, com aviso ao vigia da guarita e conferência da balança antes de descarregar "
  .repeat(3)
  .slice(0, 200)
  .trim();

export type Dataset = { name: string; partner: string; product: string; notes: string };

export const SHORT: Dataset = { name: "short names", partner: "Ana", product: "Soja", notes: "Entrega no galpão." };
export const LONG: Dataset = {
  name: "a 57-character partner, an unbroken product and 200-character notes",
  partner: COMPANY,
  product: UNBROKEN,
  notes: SPACED,
};
export const DATASETS: readonly Dataset[] = [SHORT, LONG];

export function id(n: number): string {
  return `01960000-0000-7000-8000-0000000009${String(n).padStart(2, "0")}`;
}

export function today(): string {
  return new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date());
}

export function daysFromToday(days: number): string {
  const [year, month, day] = today().split("-").map(Number);
  const date = new Date(Date.UTC(year ?? 2026, (month ?? 1) - 1, (day ?? 1) + days));
  return date.toISOString().slice(0, 10);
}

export const EXIT_MOVEMENT = "01960000-0000-7000-8000-0000000004a1";

type PurchaseData = ReturnType<typeof aPurchase>;
type SaleData = ReturnType<typeof aSale>;
type WithdrawalData = ReturnType<typeof aWithdrawal>;
type ContractData = ReturnType<typeof aContract>;

const NO_CONTRACT = {
  contract_id: null,
  contract_kind: null,
  contract_partner_name: null,
  contract_pricing: null,
  contract_price_per_sack: null,
  contract_premium: null,
  contract_quantity: null,
  contract_payment_modality: null,
} as const;

const PRICED_TITLE = {
  title_id: TITLE_ID,
  title_description: "Compra de grão em 12/03/2026",
  title_amount: 1_200_000,
  title_status: "open",
  title_overdue: false,
  title_next_due_on: daysFromToday(30),
  title_installments_count: 1,
  title_has_settlements: false,
} as const;

export type World = ReturnType<typeof worldOf>;

export function worldOf(d: Dataset) {
  const harvest = aHarvest({ id: HARVEST_ID, name: `${d.product} 2025/26`, starts_on: daysFromToday(-60), ends_on: daysFromToday(200) });
  const names = { product_name: d.product, harvest_name: harvest.name };
  const now = new Date(Date.now() - 3_600_000).toISOString();
  const earlier = new Date(Date.now() - 86_400_000 * 2).toISOString();

  const boardPrices = [
    aBoardPrice({ id: BOARD_PRICE_ID, product_name: d.product, price_per_sack: 12_150, effective_at: now, created_at: now }),
    aBoardPrice({ id: id(1), product_name: d.product, price_per_sack: 12_000, effective_at: earlier, created_at: earlier }),
  ];

  const saleFixar: ContractData = aSaleContract({
    ...names,
    partner_name: d.partner,
    notes: d.notes,
    delivered: sacks(2_000),
    fixed: sacks(1_000),
    unpriced_delivered: sacks(1_000),
    covered: sacks(500),
    uncovered: sacks(9_500),
    margin_per_sack: 500,
    margin_total: 250_000,
    margin_partial: true,
    average_linked_price: 6_000,
  });
  const purchaseFixed: ContractData = aContract({
    ...names,
    partner_name: d.partner,
    notes: d.notes,
    covered: sacks(500),
    uncovered: 0,
    margin_per_sack: 500,
    margin_total: 250_000,
    delivered: sacks(200),
  });
  const purchaseFixar: ContractData = aContract({
    ...names,
    id: id(2),
    partner_name: d.partner,
    pricing: "to_be_fixed",
    price_per_sack: null,
    premium: 100,
    payment_modality: "on_fixation",
    payment_term_days: 10,
    delivered: sacks(200),
    fixed: sacks(200),
    effective_price: null,
  });
  const closed: ContractData = aContract({
    ...names,
    id: id(3),
    partner_name: d.partner,
    status: "closed",
    closed_at: "2026-03-20T15:00:00Z",
    delivered: sacks(500),
  });
  const overdue: ContractData = aContract({
    ...names,
    id: id(4),
    partner_name: d.partner,
    payment_modality: "term",
    payment_term_days: null,
    payment_due_on: "2020-01-01",
    delivery_until: "2020-02-01",
    delivered: sacks(650),
  });
  const unused: ContractData = aContract({ ...names, id: id(6), partner_name: `${d.partner} Sem Uso` });
  const contracts = [saleFixar, purchaseFixed, purchaseFixar, closed, overdue, unused];

  const priced: PurchaseData = aPurchase({
    ...names,
    producer_name: d.partner,
    contract_partner_name: d.partner,
    stock_movement_id: MOVEMENT_ID,
    ...PRICED_TITLE,
  });
  const spot: PurchaseData = aPurchase({
    ...names,
    id: id(10),
    producer_name: d.partner,
    ...NO_CONTRACT,
    stock_movement_id: MOVEMENT_ID,
    value: 2_430_000,
    items: [
      {
        quantity: sacks(200),
        price_per_sack: 12_150,
        value: 2_430_000,
        board_price: 12_000,
        board_price_effective_at: "2026-03-10T11:00:00Z",
        board_price_id: BOARD_PRICE_ID,
      },
    ],
    spot_price: {
      board_price_id: BOARD_PRICE_ID,
      board_price: 12_000,
      board_price_effective_at: "2026-03-10T11:00:00Z",
      premium: 150,
    },
    ...PRICED_TITLE,
  });
  const pendingItem = {
    quantity: sacks(100),
    price_per_sack: null,
    value: null,
    board_price: null,
    board_price_effective_at: null,
    board_price_id: null,
  };
  const pendingPurchase: PurchaseData = aPurchase({
    ...names,
    id: id(11),
    status: "pending",
    producer_name: d.partner,
    ...NO_CONTRACT,
    quantity: sacks(100),
    purchased_on: today(),
    value: null,
    items: [pendingItem],
    stock_movement_id: MOVEMENT_ID,
  });
  const waiting: PurchaseData = { ...pendingPurchase, id: id(12), stock_movement_id: null };
  const refused: PurchaseData = aPurchase({
    ...names,
    id: id(13),
    status: "canceled",
    producer_name: d.partner,
    ...NO_CONTRACT,
    quantity: sacks(100),
    value: null,
    items: [pendingItem],
    rejection_code: "insufficient_stock",
    stock_movement_id: null,
  });
  const refusedUnknown: PurchaseData = { ...refused, id: id(14), rejection_code: "strange_code_from_the_stock_module" };
  const undone: PurchaseData = {
    ...refused,
    id: id(15),
    rejection_code: null,
    stock_movement_id: MOVEMENT_ID,
  };
  const reverted: PurchaseData = {
    ...priced,
    id: id(16),
    status: "reverted",
    title_has_settlements: true,
    title_status: "partial",
    ...NO_CONTRACT,
  };
  const settledPurchase: PurchaseData = { ...spot, id: id(17), title_has_settlements: true, title_status: "partial" };
  const purchases = [priced, spot, pendingPurchase, waiting, refused, refusedUnknown, undone, reverted, settledPurchase];

  const unpricedItem = {
    quantity: sacks(400),
    price_per_sack: null,
    value: null,
    board_price: null,
    board_price_effective_at: null,
    board_price_id: null,
    fixation_id: null,
    fixation_fixed_on: null,
    fixation_receivable_id: null,
    fixation_receivable_amount: null,
    fixation_receivable_status: null,
  };
  const pendingSale: SaleData = aSale({
    ...names,
    buyer_name: d.partner,
    contract_partner_name: d.partner,
    status: "pending",
    quantity: sacks(1_000),
    ticket_id: TICKET_ID,
    ticket_scale_code: "48230",
    unpriced_quantity: sacks(400),
    items: [aSale().items[0] ?? unpricedItem, unpricedItem],
  });
  const noBuyerSale: SaleData = aSale({
    ...names,
    id: id(20),
    buyer_id: null,
    buyer_name: null,
    ...NO_CONTRACT,
    status: "pending",
    quantity: sacks(450),
    price_per_sack: null,
    value: null,
    unpriced_quantity: sacks(450),
    items: [{ ...unpricedItem, quantity: sacks(450) }],
    ticket_id: null,
    ticket_scale_code: null,
  });
  const transferNoLousa: SaleData = aSale({
    ...names,
    id: id(21),
    buyer_name: d.partner,
    ...NO_CONTRACT,
    status: "pending",
    movement_kind: "transfer",
    quantity: sacks(100),
    price_per_sack: null,
    value: null,
    unpriced_quantity: sacks(100),
    items: [{ ...unpricedItem, quantity: sacks(100) }],
    ticket_id: null,
    ticket_scale_code: null,
  });
  const pricedTicket: SaleData = aSale({
    ...names,
    id: id(22),
    buyer_name: d.partner,
    ...NO_CONTRACT,
    price_per_sack: 6_500,
    value: 3_900_000,
    ticket_id: TICKET_ID,
    ticket_scale_code: "48213",
    title_id: TITLE_ID,
    title_description: "Venda de grão em 12/03/2026",
    title_amount: 3_900_000,
    title_status: "open",
    title_overdue: false,
    title_next_due_on: daysFromToday(10),
    title_installments_count: 1,
    title_has_settlements: false,
    items: [
      {
        ...unpricedItem,
        quantity: sacks(600),
        price_per_sack: 6_500,
        value: 3_900_000,
      },
    ],
  });
  const pricedTransfer: SaleData = {
    ...pricedTicket,
    id: id(23),
    movement_kind: "transfer",
    ticket_id: null,
    ticket_scale_code: null,
    items: [
      {
        ...unpricedItem,
        quantity: sacks(600),
        price_per_sack: 6_500,
        value: 3_900_000,
        board_price: 6_300,
        board_price_effective_at: "2026-03-10T11:00:00Z",
        board_price_id: BOARD_PRICE_ID,
      },
    ],
  };
  const pricedManual: SaleData = { ...pricedTicket, id: id(24), ticket_id: null, ticket_scale_code: null };
  const settledManual: SaleData = { ...pricedManual, id: id(25), title_has_settlements: true, title_status: "partial" };
  const revertedSale: SaleData = { ...pricedTicket, id: id(26), status: "reverted", title_has_settlements: true };
  const canceledSale: SaleData = { ...noBuyerSale, id: id(27), status: "canceled" };
  const sales = [
    pendingSale,
    noBuyerSale,
    transferNoLousa,
    pricedTicket,
    pricedTransfer,
    pricedManual,
    settledManual,
    revertedSale,
    canceledSale,
  ];

  const pendingWithdrawal: WithdrawalData = aWithdrawal({
    ...names,
    id: id(30),
    producer_name: `${d.partner} Filial`,
    status: "pending",
    charge: null,
    title_id: null,
    title_description: null,
    title_amount: null,
    title_status: null,
    title_overdue: null,
    title_next_due_on: null,
    title_installments_count: null,
    title_has_settlements: null,
  });
  const pricedWithdrawal: WithdrawalData = aWithdrawal({ ...names, producer_name: d.partner });
  const settledWithdrawal: WithdrawalData = {
    ...pricedWithdrawal,
    id: id(31),
    title_has_settlements: true,
    title_status: "partial",
  };
  const canceledWithdrawal: WithdrawalData = {
    ...pendingWithdrawal,
    id: id(32),
    status: "canceled",
  };
  const revertedWithdrawal: WithdrawalData = {
    ...settledWithdrawal,
    id: id(33),
    status: "reverted",
  };
  const withdrawals = [pricedWithdrawal, pendingWithdrawal, settledWithdrawal, canceledWithdrawal, revertedWithdrawal];
  const companyWithdrawals = [
    aCompanyWithdrawal({ ...names, recipient_name: d.partner, reason: d.notes }),
    aCompanyWithdrawal({
      ...names,
      id: id(40),
      status: "waiting",
      purpose: null,
      reason: null,
      recipient_id: null,
      recipient_name: null,
      answered_by_name: null,
      answered_at: null,
      cost: null,
    }),
  ];

  const link = aContractLink({
    ...names,
    purchase_contract: aLinkedContract({ partner_name: d.partner }),
    sale_contract: aLinkedContract({
      id: SALE_CONTRACT_ID,
      partner_id: BUYER_ID,
      partner_name: d.partner,
      pricing: "to_be_fixed",
      price_per_sack: null,
      effective_price: 13_000,
    }),
  });

  return {
    d,
    harvest,
    names,
    boardPrices,
    contracts,
    saleFixar,
    purchaseFixed,
    purchaseFixar,
    closed,
    overdue,
    unused,
    purchases,
    priced,
    spot,
    pendingPurchase,
    waiting,
    refused,
    refusedUnknown,
    undone,
    reverted,
    settledPurchase,
    sales,
    pendingSale,
    noBuyerSale,
    transferNoLousa,
    pricedTicket,
    pricedTransfer,
    pricedManual,
    settledManual,
    revertedSale,
    canceledSale,
    withdrawals,
    pendingWithdrawal,
    pricedWithdrawal,
    settledWithdrawal,
    canceledWithdrawal,
    revertedWithdrawal,
    companyWithdrawals,
    link,
  };
}

function byId<T extends { id: string }>(rows: readonly T[], fallback: T): Handler {
  return (_request, [recordId]) => ({ status: 200, body: { data: rows.find((row) => row.id === recordId) ?? fallback } });
}

function countOrPage<T>(rows: T[], countTotal: number): Handler {
  return (request) => {
    const query = new URL(request.url()).searchParams;
    if (query.get("per_page") === "1") return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: countTotal } } };
    return { status: 200, body: pageOf(rows, 20) };
  };
}

export function baseHandlers(w: World, extra: Handlers = {}): Handlers {
  const { d } = w;
  const [current, history] = w.boardPrices;
  return {
    ...signedIn(),
    "GET /board-prices": (request) => {
      const query = new URL(request.url()).searchParams;
      if (query.has("in_effect_at")) return { status: 200, body: pageOf(current ? [current] : []) };
      if (query.has("in_effect_on")) return { status: 200, body: pageOf(w.boardPrices.slice(0, 1)) };
      return { status: 200, body: pageOf(w.boardPrices, 20) };
    },
    "POST /board-prices": () => ({ status: 201, body: { data: current ?? aBoardPrice() } }),
    "DELETE /board-prices/*": () => ({ status: 200, body: { data: history ?? aBoardPrice() } }),
    "GET /contracts": (request) => {
      const query = new URL(request.url()).searchParams;
      const kind = query.get("kind");
      const rows = kind ? w.contracts.filter((each) => each.kind === kind) : w.contracts;
      return { status: 200, body: pageOf(rows, 20) };
    },
    "GET /contracts/*": byId(w.contracts, w.saleFixar),
    "POST /contracts": () => ({ status: 201, body: { data: w.purchaseFixed } }),
    "PATCH /contracts/*": () => ({ status: 200, body: { data: w.purchaseFixed } }),
    "POST /contracts/*/close": () => ({ status: 200, body: { data: w.closed } }),
    "DELETE /contracts/*": () => ({ status: 200, body: { data: w.purchaseFixed } }),
    "GET /fixations": () => ({
      status: 200,
      body: pageOf([
        aFixation(),
        aFixation({ id: id(5), used_quantity: 0, free_quantity: sacks(1_000), receivable_id: null, receivable_amount: null, receivable_status: null }),
      ]),
    }),
    "POST /fixations": () => ({ status: 201, body: { data: aFixation({ id: FIXATION_ID }) } }),
    "DELETE /fixations/*": () => ({ status: 200, body: { data: aFixation() } }),
    "GET /contract-links": () => ({ status: 200, body: pageOf([w.link]) }),
    "POST /contract-links": () => ({ status: 201, body: { data: w.link } }),
    "PATCH /contract-links/*": () => ({ status: 200, body: { data: w.link } }),
    "DELETE /contract-links/*": () => ({ status: 200, body: { data: { ...w.link, id: LINK_ID } } }),
    "GET /purchases": countOrPage(w.purchases, 2),
    "GET /purchases/*": byId(w.purchases, w.priced),
    "POST /purchases": () => ({ status: 201, body: { data: w.pendingPurchase } }),
    "PATCH /purchases/*": () => ({ status: 200, body: { data: w.spot } }),
    "GET /sales": countOrPage(w.sales, 4),
    "GET /sales/*": byId(w.sales, w.pendingSale),
    "PATCH /sales/*": () => ({ status: 200, body: { data: w.pricedTicket } }),
    "POST /sales/*/cancel": () => ({ status: 200, body: { data: w.canceledSale } }),
    "GET /withdrawals": countOrPage(w.withdrawals, 3),
    "GET /withdrawals/*": byId(w.withdrawals, w.pricedWithdrawal),
    "PATCH /withdrawals/*": () => ({ status: 200, body: { data: w.pricedWithdrawal } }),
    "POST /withdrawals/*/cancel": () => ({ status: 200, body: { data: w.canceledWithdrawal } }),
    "GET /company-withdrawals": () => ({
      status: 200,
      body: {
        data: w.companyWithdrawals,
        meta: {
          page: 1,
          per_page: 20,
          total: 2,
          totals: { quantity: sacks(80), cost: 472_000, quantity_without_cost: sacks(40) },
        },
      },
    }),
    "GET /finance/settings": () => ({ status: 200, body: { data: someSettings({ drying_cleaning_fee_per_sack: null }) } }),
    "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    "POST /invoices/issue/preview": () => ({ status: 200, body: { data: anInvoicePreview() } }),
    "GET /fiscal-profile": () => ({ status: 200, body: { data: aFiscalProfile({ environment: "homologation" }) } }),
    "GET /tickets/*": () => ({ status: 200, body: { data: aTicket() } }),
    "GET /movements/*": () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") }),
    "GET /partners": () => ({
      status: 200,
      body: pageOf([
        aPartner({ id: PRODUCER_ID, name: d.partner, types: ["producer"] }),
        aPartner({ id: BUYER_ID, name: `${d.partner} Filial`, types: ["customer"] }),
      ]),
    }),
    "GET /partners/*": (_request, [partnerId]) => ({
      status: 200,
      body: { data: aPartner({ id: partnerId, name: partnerId === BUYER_ID ? `${d.partner} Filial` : d.partner }) },
    }),
    "GET /products": () => ({ status: 200, body: pageOf([aProduct({ id: SOY_ID, name: d.product })]) }),
    "GET /products/*": () => ({ status: 200, body: { data: aProduct({ id: SOY_ID, name: d.product }) } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([w.harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: w.harvest } }),
    "GET /stock-balances": () => ({
      status: 200,
      body: pageOf([
        aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, product_name: d.product, quantity: sacks(600) }),
      ]),
    }),
    ...extra,
  };
}

export async function open(
  page: Page,
  path: string,
  dataset: Dataset,
  extra: Handlers | ((world: World) => Handlers) = {},
  { company = owner }: { company?: ReturnType<typeof aCompany> } = {},
): Promise<{ world: World; calls: string[] }> {
  const world = worldOf(dataset);
  const base = baseHandlers(world, typeof extra === "function" ? extra(world) : extra);
  const handlers = company.id === owner.id ? base : { ...base, ...signedIn({ companies: [company] }) };
  await storeActiveCompany(page, company.id);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  await waitForContent(page);
  return { world, calls };
}

export function memberWith(...permissions: string[]): ReturnType<typeof aCompany> {
  return aCompany({
    id: "c-member",
    name: "Cerealista Boa Safra",
    membership: { member_id: "m-member", role: "restricted", permissions, effective_permissions: permissions },
  });
}

export async function expectAccessible(page: Page): Promise<void> {
  await page.mouse.move(0, 0);
  const overflow = await horizontalOverflow(page);
  expect(overflow, overflow > 0 ? (await offenders(page)).join(" | ") : "").toBeLessThanOrEqual(0);
  expect(await wcagViolations(page)).toEqual([]);
}

export async function offenders(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const width = document.documentElement.clientWidth;
    const found: string[] = [];
    for (const element of Array.from(document.querySelectorAll<HTMLElement>("body *"))) {
      const rect = element.getBoundingClientRect();
      if (rect.width === 0 || rect.right <= width + 1) continue;
      let parent = element.parentElement;
      let clipped = false;
      while (parent && parent !== document.body) {
        const style = getComputedStyle(parent);
        if (/(auto|scroll|hidden)/.test(style.overflowX) && parent.getBoundingClientRect().right <= width + 1) {
          clipped = true;
          break;
        }
        parent = parent.parentElement;
      }
      if (clipped) continue;
      const text = (element.textContent ?? "").trim().slice(0, 30);
      found.push(`${element.tagName.toLowerCase()} "${text}" right=${Math.round(rect.right)} of ${width}`);
    }
    return found.slice(0, 4);
  });
}

export async function expectReachable(page: Page, target: Locator): Promise<void> {
  await expect(target).toBeVisible();
  await waitForAnimations(page);
  const box = await target.boundingBox();
  const viewport = page.viewportSize();
  const width = viewport?.width ?? 0;
  const height = viewport?.height ?? 0;
  expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(width + 0.5);
  expect(box?.x ?? 0).toBeGreaterThanOrEqual(-0.5);
  expect(box?.y ?? 0).toBeGreaterThanOrEqual(-0.5);
  const scrolls = await target.evaluate((element) => {
    let node: HTMLElement | null = element as HTMLElement;
    while (node) {
      const style = getComputedStyle(node);
      if (/(auto|scroll)/.test(style.overflowY) && node.scrollHeight > node.clientHeight) return true;
      node = node.parentElement;
    }
    return false;
  });
  if (!scrolls) expect((box?.y ?? 0) + (box?.height ?? 0)).toBeLessThanOrEqual(height + 0.5);
}

export function onPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

export { anInvoice, errorBody, pageOf, PURCHASE_ID, SALE_ID, WITHDRAWAL_ID, CONTRACT_ID, SALE_CONTRACT_ID, TITLE_ID };
