import { expect, test, type Page } from "@playwright/test";

import {
  BOARD_PRICE_ID,
  BUYER_ID,
  HARVEST_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  SALE_ID,
  SOY_ID,
  TICKET_ID,
  TITLE_ID,
  WITHDRAWAL_ID,
  aBoardPrice,
  aPurchase,
  aSale,
  aSaleContract,
  aTicket,
  aWithdrawal,
  sacks,
  someSettings,
} from "@/features/finance/test/factories";
import { aHarvest, aPartner, aProduct, aStockBalance, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";
import { answerNote } from "./support/producer-note";

const COMPANY = "Cooperativa Agropecuária dos Produtores Rurais de Marília";
const UNBROKEN = "Sojaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

type Dataset = { name: string; partner: string; product: string };

const DATASETS: readonly Dataset[] = [
  { name: "short names", partner: "Ana", product: "Soja" },
  { name: "a 57-character partner and an unbroken product", partner: COMPANY, product: UNBROKEN },
];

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

function today(): string {
  return new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date());
}

function handlers({ partner, product }: Dataset, extra: Handlers = {}): Handlers {
  const harvest = aHarvest({ id: HARVEST_ID, name: `${product} 2025/26` });
  const names = { product_name: product, harvest_name: harvest.name };
  const priced = aPurchase({
    ...names,
    producer_name: partner,
    contract_partner_name: partner,
    stock_movement_id: "01960000-0000-7000-8000-0000000004a1",
    title_id: TITLE_ID,
    title_description: `Compra de ${product} em 12/03/2026`,
    title_amount: 1_200_000,
    title_status: "open",
    title_overdue: false,
    title_next_due_on: "2026-04-11",
    title_installments_count: 1,
    title_has_settlements: false,
  });
  const pending = aPurchase({
    ...names,
    id: "01960000-0000-7000-8000-0000000002e2",
    status: "pending",
    producer_name: partner,
    contract_id: null,
    contract_kind: null,
    contract_partner_name: null,
    contract_pricing: null,
    contract_price_per_sack: null,
    contract_quantity: null,
    contract_payment_modality: null,
    purchased_on: today(),
    value: null,
    items: [
      { quantity: sacks(200), price_per_sack: null, value: null, board_price: null, board_price_effective_at: null, board_price_id: null },
    ],
  });
  const purchases = [priced, pending];
  const sale = aSale({
    ...names,
    buyer_name: partner,
    contract_partner_name: partner,
    status: "pending",
    quantity: sacks(1_000),
    ticket_id: TICKET_ID,
    ticket_scale_code: "48230",
    unpriced_quantity: sacks(400),
    items: [aSale().items[0] ?? unpricedItem, unpricedItem],
  });
  const pricedSale = aSale({
    ...names,
    id: "01960000-0000-7000-8000-0000000002f2",
    buyer_name: partner,
    movement_kind: "transfer",
    contract_id: null,
    contract_pricing: null,
  });
  const withdrawal = aWithdrawal({ ...names, producer_name: partner });
  const pendingWithdrawal = aWithdrawal({
    ...names,
    id: "01960000-0000-7000-8000-0000000003b2",
    producer_name: `${partner} Filial`,
    status: "pending",
    charge: null,
    title_id: null,
  });
  const now = new Date(Date.now() - 3_600_000).toISOString();
  return {
    ...signedIn(),
    "GET /purchases": (request) => {
      const query = new URL(request.url()).searchParams;
      if (query.get("per_page") === "1") return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 1 } } };
      return { status: 200, body: pageOf(purchases, 20) };
    },
    "GET /purchases/*": (_request, [id]) => ({
      status: 200,
      body: { data: purchases.find((each) => each.id === id) ?? priced },
    }),
    "POST /purchases": () => ({ status: 201, body: { data: pending } }),
    "GET /sales": (request) => {
      const query = new URL(request.url()).searchParams;
      if (query.get("per_page") === "1") return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 4 } } };
      return { status: 200, body: pageOf([sale, pricedSale], 20) };
    },
    "GET /sales/*": (_request, [id]) => ({ status: 200, body: { data: id === pricedSale.id ? pricedSale : sale } }),
    "GET /withdrawals": (request) => {
      const query = new URL(request.url()).searchParams;
      if (query.get("per_page") === "1") return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 3 } } };
      return { status: 200, body: pageOf([withdrawal, pendingWithdrawal], 20) };
    },
    "GET /withdrawals/*": (_request, [id]) => ({
      status: 200,
      body: { data: id === pendingWithdrawal.id ? pendingWithdrawal : withdrawal },
    }),
    "GET /finance/settings": () => ({ status: 200, body: { data: someSettings({ drying_cleaning_fee_per_sack: null }) } }),
    "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    "GET /board-prices": () => ({
      status: 200,
      body: pageOf([aBoardPrice({ product_name: product, effective_at: now, created_at: now })]),
    }),
    "GET /contracts": () => ({ status: 200, body: pageOf([aSaleContract({ partner_name: partner, ...names })]) }),
    "GET /contracts/*": () => ({ status: 200, body: { data: aSaleContract({ partner_name: partner, ...names }) } }),
    "GET /partners": () => ({
      status: 200,
      body: pageOf([aPartner({ id: PRODUCER_ID, name: partner }), aPartner({ id: BUYER_ID, name: `${partner} Filial` })]),
    }),
    "GET /partners/*": (_request, [id]) => ({
      status: 200,
      body: { data: aPartner({ id, name: id === BUYER_ID ? `${partner} Filial` : partner }) },
    }),
    "GET /products": () => ({ status: 200, body: pageOf([aProduct({ id: SOY_ID, name: product })]) }),
    "GET /products/*": () => ({ status: 200, body: { data: aProduct({ id: SOY_ID, name: product }) } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    "GET /stock-balances": () => ({
      status: 200,
      body: pageOf([aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, product_name: product, quantity: sacks(600) })]),
    }),
    "GET /tickets/*": () => ({ status: 200, body: { data: aTicket() } }),
    ...extra,
  };
}

async function open(page: Page, path: string, dataset: Dataset, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers(dataset, extra));
  await page.goto(path);
  await waitForHydration(page);
}

async function expectAccessible(page: Page) {
  await page.mouse.move(0, 0);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  expect(await wcagViolations(page)).toEqual([]);
}

async function expectInsideViewport(page: Page, role: "dialog" | "menu" | "alertdialog") {
  const element = page.getByRole(role);
  await expect(element).toBeVisible();
  const box = await element.boundingBox();
  const viewport = page.viewportSize();
  expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual((viewport?.width ?? 0) + 0.5);
  expect(box?.x ?? 0).toBeGreaterThanOrEqual(-0.5);
}

for (const dataset of DATASETS) {
  test.describe(`Compras, vendas e retiradas with ${dataset.name}`, () => {
    test("lists the purchases with the attention strip and keeps the row menu inside the screen", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/compras", dataset);
      await expect(page).toHaveTitle("Compras de grão · SCVC Sistemas");
      await expect(page.getByRole("heading", { level: 1, name: "Compras de grão" })).toBeVisible();
      await expect(page.getByText("1 compra está sem preço e ainda não gerou conta a pagar.")).toBeVisible();
      await expect(page.getByText("2 compras", { exact: true })).toBeVisible();
      await expectAccessible(page);
      await page.getByRole("button", { name: `Ações da compra de ${dataset.partner}` }).first().click();
      await expectInsideViewport(page, "menu");
    });

    test("shows a purchase without price and its price dialog", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/compras/01960000-0000-7000-8000-0000000002e2", dataset);
      await expect(page.getByRole("heading", { level: 1, name: `Compra de ${dataset.product}` })).toBeVisible();
      await expect(page).toHaveTitle(`Compra de ${dataset.product} · SCVC Sistemas`);
      await expect(page.getByRole("heading", { level: 2, name: "Situação: Sem preço" })).toBeVisible();
      await expect(page.getByRole("heading", { level: 2, name: "Notas fiscais" })).toBeVisible();
      await expectAccessible(page);

      const opener = page.getByRole("status").getByRole("button", { name: "Definir preço" });
      await opener.click();
      const dialog = page.getByRole("dialog", { name: `Definir o preço da compra de ${dataset.product}` });
      await expect(dialog.getByText(/^Lousa usada: R\$/)).toBeVisible();
      await expectInsideViewport(page, "dialog");
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      expect(await wcagViolations(page)).toEqual([]);
      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();
      await expect(opener).toBeFocused();
    });

    test("shows a priced purchase with its values and conta", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/compras/${PURCHASE_ID}`, dataset);
      await expect(page.getByRole("heading", { level: 2, name: "Situação: Precificada" })).toBeVisible();
      await expect(page.getByText("Preço do contrato").first()).toBeVisible();
      await expectAccessible(page);
      await page.getByRole("button", { name: "Mais ações" }).click();
      await expectInsideViewport(page, "menu");
      await page.keyboard.press("Escape");
      await page.getByRole("button", { name: "Estornar compra" }).click();
      await expect(page.getByRole("alertdialog", { name: `Estornar a compra de ${dataset.product}?` })).toBeVisible();
      await expectInsideViewport(page, "alertdialog");
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("registers a purchase at the lousa, and Enter in the parcelas does not submit", { tag: "@visual" }, async ({ page }) => {
      let body: unknown = null;
      await open(page, "/comercial/compras/nova", dataset, {
        "POST /purchases": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: aPurchase() } };
        },
      });
      await expect(page.getByRole("heading", { level: 1, name: "Registrar compra" })).toBeVisible();
      await page.getByRole("combobox", { name: "Produtor" }).click();
      await page.getByRole("option", { name: new RegExp(`^${dataset.partner}`) }).first().click();
      await page.getByRole("combobox", { name: "Produto", exact: true }).click();
      await page.getByRole("option", { name: new RegExp(`^${dataset.product}`) }).click();
      await expect(page.getByRole("combobox", { name: "Safra" })).toContainText(`${dataset.product} 2025/26`);
      await page.getByRole("textbox", { name: "Quantidade" }).fill("200");
      await expect(page.getByText(/^Lousa usada: R\$/)).toBeVisible();
      await answerNote(page);
      await page.getByRole("radio", { name: "Parcelar" }).check();
      await page.getByRole("textbox", { name: "Dividir em" }).fill("2");
      await page.getByRole("textbox", { name: "Dividir em" }).press("Enter");
      await expect(page.getByRole("textbox", { name: "Valor da parcela 2" })).toBeVisible();
      expect(body).toBeNull();
      await expectAccessible(page);
      await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
      await expect.poll(() => body).not.toBeNull();
      expect(body).toMatchObject({
        producer_id: PRODUCER_ID,
        product_id: SOY_ID,
        harvest_id: HARVEST_ID,
        quantity: sacks(200),
        producer_note: "with_note",
        spot_price: { board_price_id: BOARD_PRICE_ID, premium: 0 },
      });
    });

    test("lists the sales and opens a sale waiting for a fixation", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/vendas", dataset);
      await expect(page).toHaveTitle("Vendas · SCVC Sistemas");
      await expect(page.getByText("4 vendas estão pendentes e ainda não geraram conta a receber.")).toBeVisible();
      await expectAccessible(page);

      await page.goto(`/comercial/vendas/${SALE_ID}`);
      await waitForHydration(page);
      await expect(page.getByRole("heading", { level: 1, name: `Venda de ${dataset.product}` })).toBeVisible();
      await expect(page.getByRole("heading", { level: 2, name: "Situação: Pendente" })).toBeVisible();
      await expect(page.getByRole("link", { name: "Registrar fixação no contrato" })).toBeVisible();
      await expectAccessible(page);

      await page.getByRole("status").getByRole("button", { name: "Definir comprador e preço" }).click();
      const dialog = page.getByRole("dialog", { name: "Definir o comprador e o preço" });
      await expect(dialog.getByRole("radio", { name: "Contrato de venda" })).toBeChecked();
      await expectInsideViewport(page, "dialog");
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      expect(await wcagViolations(page)).toEqual([]);
      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();

      await page.getByRole("button", { name: "Cancelar venda" }).click();
      await expect(page.getByRole("alertdialog", { name: "Cancelar esta venda?" })).toBeVisible();
      await expectInsideViewport(page, "alertdialog");
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("shows a priced sale to a producer with the notes block", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/vendas/01960000-0000-7000-8000-0000000002f2", dataset);
      await expect(page.getByRole("heading", { level: 2, name: "Situação: Precificada" })).toBeVisible();
      await expect(page.getByRole("button", { name: "Emitir nota fiscal" })).toBeEnabled();
      await expectAccessible(page);
    });

    test("lists the withdrawals and sets the fee of one", { tag: "@visual" }, async ({ page }) => {
      let body: unknown = null;
      await open(page, "/comercial/retiradas", dataset, {
        "PATCH /withdrawals/*": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: aWithdrawal() } };
        },
      });
      await expect(page).toHaveTitle("Retiradas · SCVC Sistemas");
      await expect(page.getByText("A taxa de secagem e limpeza ainda não foi definida.")).toBeVisible();
      await expectAccessible(page);

      await page.goto(`/comercial/retiradas/${WITHDRAWAL_ID}`);
      await waitForHydration(page);
      await expect(page.getByRole("heading", { level: 1, name: `Retirada de ${dataset.product}` })).toBeVisible();
      await expectAccessible(page);
      await page.getByRole("status").getByRole("button", { name: "Definir taxa" }).click();
      const dialog = page.getByRole("dialog", { name: `Definir a taxa da retirada de ${dataset.product}` });
      const fee = dialog.getByRole("textbox", { name: "Taxa de secagem e limpeza" });
      await expect(fee).toBeFocused();
      await expectInsideViewport(page, "dialog");
      expect(await wcagViolations(page)).toEqual([]);
      await fee.fill("");
      await fee.pressSequentially("250");
      await fee.press("Enter");
      await expect(dialog).toBeHidden();
      expect(body).toEqual({ fee_per_sack: 250 });
    });
  });
}

test("a shareholder's withdrawal has no fee; one gets a fee and has it taken out again", async ({ page }) => {
  const dataset: Dataset = { name: "short names", partner: "Ana", product: "Soja" };
  const bodies: unknown[] = [];
  const noFee = {
    title_id: null,
    title_description: null,
    title_amount: null,
    title_status: null,
    title_overdue: null,
    title_next_due_on: null,
    title_installments_count: null,
  };
  let withdrawal = aWithdrawal({
    product_name: dataset.product,
    fee_exemption: "shareholder",
    charge: { fee_per_sack: 0, value: 0 },
    ...noFee,
  });
  await open(page, "/financeiro/configuracoes", dataset, {
    "GET /withdrawals/*": () => ({ status: 200, body: { data: withdrawal } }),
    "PATCH /withdrawals/*": (request) => {
      const body = request.postDataJSON() as { fee_per_sack: number };
      bodies.push(body);
      withdrawal = aWithdrawal({
        product_name: dataset.product,
        fee_exemption: "shareholder",
        charge: { fee_per_sack: body.fee_per_sack, value: body.fee_per_sack * 300 },
        ...(body.fee_per_sack === 0 ? noFee : { title_amount: body.fee_per_sack * 300 }),
      });
      return { status: 200, body: { data: withdrawal } };
    },
  });
  await expect(page.getByText("As retiradas dos sócios saem sem a taxa de secagem e limpeza.")).toBeVisible();
  await expect(page.getByRole("switch", { name: "Retiradas de sócios sem taxa" })).toHaveCount(0);

  await page.goto(`/comercial/retiradas/${WITHDRAWAL_ID}`);
  await waitForHydration(page);
  await expect(page.getByText("Sócio · sem taxa").first()).toBeVisible();
  for (const [typed, badge] of [
    ["200", "Sócio · taxa manual"],
    ["0", "Sócio · sem taxa"],
  ] as const) {
    await page.getByRole("button", { name: "Definir taxa" }).first().click();
    const dialog = page.getByRole("dialog", { name: `Definir a taxa da retirada de ${dataset.product}` });
    const fee = dialog.getByRole("textbox", { name: "Taxa de secagem e limpeza" });
    await fee.fill("");
    await fee.pressSequentially(typed);
    await fee.press("Enter");
    await expect(dialog).toBeHidden();
    await expect(page.getByText(badge).first()).toBeVisible();
  }
  expect(bodies).toEqual([{ fee_per_sack: 200 }, { fee_per_sack: 0 }]);
});
