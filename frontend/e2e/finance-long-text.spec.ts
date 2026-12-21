import { expect, test, type Page } from "@playwright/test";

import {
  ACCOUNT_ID,
  FREIGHT_ID,
  INPUT_PURCHASE_ID,
  PARTNER_ID,
  TITLE_ID,
  aCashBox,
  aCategory,
  aFreight,
  aSettlement,
  aTicket,
  aTitle,
  aTransaction,
  anAccount,
  anInputPurchase,
  anInputPurchaseItem,
  anInstallment,
} from "@/features/finance/test/factories";
import { aMovement, aMovementLine, aPartner, aProduct, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const SPACED = "Pagamento da conta de energia elétrica da sede e dos galpões da fazenda de cima e de baixo "
  .repeat(3)
  .slice(0, 200)
  .trim();

type Dataset = { name: string; word: string; long: string };

const COMPANY = "Cooperativa Agropecuária dos Produtores Rurais de Marília";

const DATASETS: readonly Dataset[] = [
  { name: "a 57-character company name", word: COMPANY, long: COMPANY },
  { name: "a 200-character text with spaces", word: SPACED.slice(0, 60).trim(), long: SPACED },
];

const entry = aMovement({
  id: "01960000-0000-7000-8000-000000000301",
  kind: "entry",
  origin: "input_purchase",
  origin_id: INPUT_PURCHASE_ID,
  transfer_purpose: null,
  lines: [aMovementLine({ product_name: "Diesel S10", quantity: 2_000_000 })],
});

function handlers({ word, long }: Dataset): Handlers {
  const accounts = [
    anAccount({ name: long, bank: { bank_code: "748", branch: "0101", number: "12345678901234567890" } }),
    aCashBox({ id: "a-word", name: word }),
  ];
  const title = aTitle({
    description: long,
    partner_name: word,
    category_name: word,
    settlements: [aSettlement({ account_name: word })],
    has_settlements: true,
    installments: [
      anInstallment({ number: 1, amount: 100_000, settled: 100_000, open: 0, status: "settled" }),
      anInstallment({ number: 2, due_on: "2026-12-02", amount: 84_000, open: 84_000 }),
    ],
  });
  const purchase = anInputPurchase({
    supplier_name: word,
    items: [anInputPurchaseItem({ product_name: word }), anInputPurchaseItem({ product_name: long })],
    category_name: word,
  });
  const freight = aFreight({ carrier_name: word });
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf(accounts) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: accounts[0] } }),
    "GET /categories": () => ({
      status: 200,
      body: pageOf([aCategory({ name: long }), aCategory({ id: "w", name: word, system_key: "grain_purchase" })]),
    }),
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory({ name: long }) } }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: PARTNER_ID, name: word })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: PARTNER_ID, name: word }) } }),
    "GET /products": () => ({ status: 200, body: pageOf([aProduct({ name: word, category: "fuel", unit: "liter" })]) }),
    "GET /transactions": () => ({
      status: 200,
      body: pageOf(
        [
          aTransaction({ description: long, account_name: word, category_name: word }),
          aTransaction({
            id: "t2",
            description: word,
            origin: "transfer",
            category_name: null,
            counterpart_account_id: ACCOUNT_ID,
            counterpart_account_name: word,
          }),
        ],
        20,
      ),
    }),
    "GET /titles": () => ({
      status: 200,
      body: {
        data: [title],
        meta: { page: 1, per_page: 20, total: 1, totals: { open_amount: 84_000, overdue_amount: 0 } },
      },
    }),
    "GET /titles/*": () => ({ status: 200, body: { data: title } }),
    "GET /input-purchases": () => ({ status: 200, body: pageOf([purchase], 20) }),
    "GET /input-purchases/*": () => ({ status: 200, body: { data: purchase } }),
    "GET /movements": () => ({ status: 200, body: pageOf([entry]) }),
    "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    "GET /freights": () => ({ status: 200, body: pageOf([freight], 20) }),
    "GET /freights/*": () => ({ status: 200, body: { data: freight } }),
    "GET /tickets": () => ({ status: 200, body: pageOf([aTicket()], 20) }),
    "GET /tickets/*": () => ({ status: 200, body: { data: aTicket() } }),
    "GET /finance/reports/categories": () => ({
      status: 200,
      body: {
        data: [
          { category_id: "e1", category_name: long, kind: "expense", system_key: null, due: 184_000, done: 0 },
          { category_id: "e2", category_name: word, kind: "expense", system_key: null, due: 0, done: 5_000 },
        ],
      },
    }),
  };
}

async function open(page: Page, path: string, dataset: Dataset) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers(dataset));
  await page.goto(path);
  await waitForHydration(page);
}

async function offenders(page: Page): Promise<string[]> {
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

async function expectInside(page: Page) {
  await page.mouse.move(0, 0);
  const overflow = await horizontalOverflow(page);
  expect(overflow, overflow > 0 ? (await offenders(page)).join(" | ") : "").toBeLessThanOrEqual(0);
}

const PAGES: ReadonlyArray<readonly [string, string]> = [
  ["/financeiro/contas", "Contas e caixa"],
  [`/financeiro/contas/${ACCOUNT_ID}`, ""],
  ["/financeiro/lancamentos", "Lançamentos"],
  ["/financeiro/lancamentos/novo?tipo=transferencia", "Novo lançamento"],
  ["/financeiro/categorias", "Categorias"],
  ["/financeiro/resumo-por-categoria", "Resumo por categoria"],
  ["/financeiro/contas-a-pagar", "Contas a pagar"],
  [`/financeiro/contas-a-pagar/${TITLE_ID}`, ""],
  [`/financeiro/contas-a-pagar/${TITLE_ID}/editar`, ""],
  ["/financeiro/compras-de-insumos", "Compras de insumos"],
  [`/financeiro/compras-de-insumos/${INPUT_PURCHASE_ID}`, "Compra de insumos"],
  ["/financeiro/fretes", "Fretes"],
  [`/financeiro/fretes/${FREIGHT_ID}`, ""],
  [`/financeiro/contas-a-pagar/nova?parceiro=${PARTNER_ID}`, "Nova conta a pagar"],
  [`/financeiro/contas-a-receber/nova?parceiro=${PARTNER_ID}`, "Nova conta a receber"],
  ["/financeiro/fretes/novo?ticket=01960000-0000-7000-8000-0000000001e1", "Registrar frete"],
  ["/financeiro/compras-de-insumos/nova", "Registrar compra de insumos"],
];

for (const dataset of DATASETS) {
  test.describe(`Financeiro with ${dataset.name}`, () => {
    for (const [path, heading] of PAGES) {
      test(`keeps ${path} inside the screen`, { tag: "@visual" }, async ({ page }) => {
        await open(page, path, dataset);

        await expect(page.getByRole("heading", { level: 1, name: heading || undefined })).toBeVisible();
        await expectInside(page);
        expect(await wcagViolations(page)).toEqual([]);
      });
    }

    test("keeps the compra de insumos form inside the screen after choosing a long supplier and product", { tag: "@visual" }, async ({
      page,
    }) => {
      await open(page, "/financeiro/compras-de-insumos/nova", dataset);

      await page.getByRole("combobox", { name: "Fornecedor" }).click();
      await page.getByRole("option").first().click();
      await page.getByRole("combobox", { name: "Categoria" }).click();
      await page.getByRole("option").first().click();
      await page.getByRole("combobox", { name: "Produto do item 1" }).click();
      await page.getByRole("option").first().click();
      await page.getByRole("textbox", { name: "Quantidade do item 1" }).fill("10");
      await page.getByRole("textbox", { name: "Custo total do item 1" }).fill("100,00");
      await expect(page.getByRole("combobox", { name: "Fornecedor" })).not.toContainText("Escolha");
      await expectInside(page);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("keeps the baixa dialog inside the screen", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, dataset);

      await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
      const dialog = page.getByRole("dialog");
      await expect(dialog).toBeVisible();
      const box = await dialog.boundingBox();
      const viewport = page.viewportSize();
      expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual((viewport?.width ?? 0) + 0.5);
      expect(box?.x ?? 0).toBeGreaterThanOrEqual(-0.5);
      await expectInside(page);
      expect(await wcagViolations(page)).toEqual([]);
    });

    test("keeps the row menu of a long conta inside the screen", async ({ page }) => {
      await open(page, "/financeiro/contas-a-pagar", dataset);

      await page.getByRole("button", { name: /^Ações da conta / }).click();
      const menu = page.getByRole("menu");
      await expect(menu).toBeVisible();
      const box = await menu.boundingBox();
      const viewport = page.viewportSize();
      expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual((viewport?.width ?? 0) + 0.5);
      expect(box?.x ?? 0).toBeGreaterThanOrEqual(-0.5);
    });
  });
}
