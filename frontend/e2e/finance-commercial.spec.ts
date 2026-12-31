import { expect, test, type Page } from "@playwright/test";

import {
  BUYER_ID,
  CONTRACT_ID,
  HARVEST_ID,
  PRODUCER_ID,
  SALE_CONTRACT_ID,
  SOY_ID,
  aBoardPrice,
  aContract,
  aContractLink,
  aFixation,
  aLinkedContract,
  aPurchase,
  aSale,
  aSaleContract,
  sacks,
} from "@/features/finance/test/factories";
import { aHarvest, aPartner, aProduct, pageOf } from "@/test/factories";

import { continueTo } from "./finance-brokerage-world";
import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { waitForContent } from "./support/loading";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const COMPANY = "Cooperativa Agropecuária dos Produtores Rurais de Marília";
const UNBROKEN = "Sojaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

type Dataset = { name: string; partner: string; product: string };

const DATASETS: readonly Dataset[] = [
  { name: "short names", partner: "Empresa B", product: "Soja" },
  { name: "a 57-character partner and an unbroken product", partner: COMPANY, product: UNBROKEN },
];

function handlers({ partner, product }: Dataset, extra: Handlers = {}): Handlers {
  const harvest = aHarvest({ id: HARVEST_ID, name: `${product} 2025/26`, starts_on: "2026-09-01", ends_on: "2099-04-30" });
  const now = new Date(Date.now() - 3_600_000).toISOString();
  const prices = [
    aBoardPrice({ product_name: product, price_per_sack: 12_150, effective_at: now, created_at: now }),
    aBoardPrice({ id: "bp2", product_name: product, effective_at: "2026-03-10T11:00:00Z" }),
  ];
  const sale = aSaleContract({
    partner_name: partner,
    product_name: product,
    harvest_name: harvest.name,
    delivered: sacks(1_000),
    fixed: sacks(1_000),
    unpriced_delivered: sacks(400),
    covered: sacks(500),
    uncovered: sacks(9_500),
    margin_per_sack: 500,
    margin_total: null,
    margin_partial: true,
    average_linked_price: 6_000,
  });
  const purchase = aContract({ partner_name: partner, product_name: product, harvest_name: harvest.name, covered: sacks(500), uncovered: 0, margin_per_sack: 500, margin_total: 250_000 });
  const free = aContract({ id: "c-free", partner_name: `${partner} Filial`, product_name: product, harvest_name: harvest.name });
  const link = aContractLink({
    product_name: product,
    harvest_name: harvest.name,
    purchase_contract: aLinkedContract({ partner_name: partner }),
    sale_contract: aLinkedContract({
      id: SALE_CONTRACT_ID,
      partner_id: BUYER_ID,
      partner_name: partner,
      pricing: "to_be_fixed",
      price_per_sack: null,
      effective_price: 13_000,
    }),
  });
  const contracts = [sale, purchase, free];
  return {
    ...signedIn(),
    "GET /board-prices": (request) => {
      const query = new URL(request.url()).searchParams;
      if (query.has("in_effect_at")) return { status: 200, body: pageOf([prices[0]]) };
      return { status: 200, body: pageOf(prices, 20) };
    },
    "POST /board-prices": () => ({ status: 201, body: { data: prices[0] } }),
    "GET /contracts": (request) => {
      const query = new URL(request.url()).searchParams;
      const kind = query.get("kind");
      return { status: 200, body: pageOf(kind ? contracts.filter((each) => each.kind === kind) : contracts, 20) };
    },
    "GET /contracts/*": (_request, [id]) =>
      id === "next-number"
        ? { status: 200, body: { data: { number: "004/2026" } } }
        : { status: 200, body: { data: contracts.find((each) => each.id === id) ?? sale } },
    "POST /contracts": () => ({ status: 201, body: { data: purchase } }),
    "GET /fixations": () => ({
      status: 200,
      body: pageOf([aFixation(), aFixation({ id: "f2", used_quantity: 0, receivable_id: null, receivable_amount: null, receivable_status: null })]),
    }),
    "POST /fixations": () => ({ status: 201, body: { data: aFixation() } }),
    "GET /contract-links": () => ({ status: 200, body: pageOf([link]) }),
    "POST /contract-links": () => ({ status: 201, body: { data: link } }),
    "GET /purchases": () => ({ status: 200, body: pageOf([aPurchase({ producer_name: partner, product_name: product })], 10) }),
    "GET /sales": () => ({ status: 200, body: pageOf([aSale({ buyer_name: partner, product_name: product })], 10) }),
    "GET /partners": () => ({
      status: 200,
      body: pageOf([aPartner({ id: BUYER_ID, name: partner }), aPartner({ id: PRODUCER_ID, name: `${partner} Filial` })]),
    }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: BUYER_ID, name: partner }) } }),
    "GET /products": () => ({ status: 200, body: pageOf([aProduct({ id: SOY_ID, name: product })]) }),
    "GET /products/*": () => ({ status: 200, body: { data: aProduct({ id: SOY_ID, name: product }) } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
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
  test.describe(`Comercial with ${dataset.name}`, () => {
    test("shows the lousa and posts a price", { tag: "@visual" }, async ({ page }) => {
      let posted: unknown = null;
      await open(page, "/comercial/lousa", dataset, {
        "POST /board-prices": (request) => {
          posted = request.postDataJSON();
          return { status: 201, body: { data: aBoardPrice() } };
        },
      });
      await expect(page).toHaveTitle("Lousa · SCVC Sistemas");
      await expect(page.getByRole("heading", { level: 1, name: "Lousa" })).toBeVisible();
      await expect(page.getByRole("heading", { level: 2, name: "Em vigor agora" })).toBeVisible();
      await expect(page.getByRole("heading", { level: 2, name: "Histórico" })).toBeVisible();
      await expectAccessible(page);

      await page.getByRole("button", { name: `Atualizar a lousa de ${dataset.product}` }).click();
      const dialog = page.getByRole("dialog", { name: "Lançar lousa" });
      await expect(dialog).toBeVisible();
      await expect(dialog.getByRole("textbox", { name: "Preço por saca" })).toBeFocused();
      await expectInsideViewport(page, "dialog");
      expect(await wcagViolations(page)).toEqual([]);
      await dialog.getByRole("textbox", { name: "Preço por saca" }).pressSequentially("12300");
      await page.keyboard.press("Enter");
      await expect(dialog).toBeHidden();
      expect(posted).toMatchObject({ product_id: SOY_ID, price_per_sack: 12_300 });
      await expect(page.getByText("Lousa lançada.")).toBeVisible();
    });

    test("lists the contracts and keeps the row menu inside the screen", { tag: "@visual" }, async ({ page }) => {
      await open(page, "/comercial/contratos", dataset);
      await expect(page).toHaveTitle("Contratos · SCVC Sistemas");
      await expect(page.getByText("3 contratos", { exact: true })).toBeVisible();
      await expectAccessible(page);

      await page.getByRole("button", { name: `Ações do contrato com ${dataset.partner}` }).first().click();
      await expectInsideViewport(page, "menu");
    });

    test("shows a sale contract a fixar with its sections", { tag: "@visual" }, async ({ page }) => {
      test.slow();
      await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, dataset);
      await waitForContent(page);
      await expect(page.getByRole("heading", { level: 1, name: `Contrato de venda · ${dataset.partner}` })).toBeVisible();
      await expect(page).toHaveTitle(`Contrato de venda · ${dataset.partner} · SCVC Sistemas`);
      await expect(page.getByRole("heading", { level: 2, name: "Fixações" })).toBeVisible();
      await expect(page.getByRole("heading", { level: 2, name: "Entregas (vendas)" })).toBeVisible();
      await expect(page.getByRole("heading", { level: 2, name: "Ligações" })).toBeVisible();
      await expect(page.getByText("Valor muito grande").first()).toBeVisible();
      await expectAccessible(page);

      await page.getByRole("button", { name: "Registrar fixação" }).first().click();
      const fixation = page.getByRole("dialog", { name: "Registrar fixação" });
      await expect(fixation.getByRole("textbox", { name: "Quantidade fixada" })).toBeFocused();
      await fixation.getByRole("textbox", { name: "Preço por saca (do comprador)" }).pressSequentially("13000");
      await expect(fixation.getByText(/^Valor da fixação/).first()).toBeVisible();
      await expectInsideViewport(page, "dialog");
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      expect(await wcagViolations(page)).toEqual([]);
      await page.keyboard.press("Escape");
      await expect(fixation).toBeHidden();
      await expect(page.getByRole("button", { name: "Registrar fixação" }).first()).toBeFocused();
    });

    test("links a purchase contract to a sale contract", { tag: "@visual" }, async ({ page }) => {
      let body: unknown = null;
      await open(page, `/comercial/contratos/${CONTRACT_ID}`, dataset, {
        "GET /contract-links": () => ({ status: 200, body: pageOf([]) }),
        "GET /contracts/*": () => ({
          status: 200,
          body: {
            data: aContract({
              partner_name: dataset.partner,
              product_name: dataset.product,
              harvest_name: `${dataset.product} 2025/26`,
            }),
          },
        }),
        "GET /contracts": (request) => {
          const kind = new URL(request.url()).searchParams.get("kind");
          return {
            status: 200,
            body: pageOf(kind === "sale" ? [aSaleContract({ partner_name: dataset.partner, harvest_name: `${dataset.product} 2025/26` })] : [], 20),
          };
        },
        "POST /contract-links": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: aContractLink() } };
        },
      });
      await expect(page.getByRole("heading", { level: 1, name: `Contrato de compra · ${dataset.partner}` })).toBeVisible();
      await expectAccessible(page);

      await page.getByRole("button", { name: "Ligar a contrato de venda" }).first().click();
      const dialog = page.getByRole("dialog", { name: "Ligar a contrato de venda" });
      await expect(dialog.getByRole("combobox", { name: "Contrato de venda" })).toContainText(dataset.partner);
      await expect(dialog.getByRole("textbox", { name: "Quantidade ligada" })).toHaveValue("500,00");
      await expectInsideViewport(page, "dialog");
      expect(await wcagViolations(page)).toEqual([]);
      await dialog.getByRole("button", { name: "Ligar contratos" }).click();
      await expect(dialog).toBeHidden();
      expect(body).toEqual({ sale_contract_id: SALE_CONTRACT_ID, purchase_contract_id: CONTRACT_ID, quantity: sacks(500) });
    });

    test("registers a contract with the payment sentence", { tag: "@visual" }, async ({ page }) => {
      let body: unknown = null;
      await open(page, `/comercial/contratos/novo?tipo=purchase&produto=${SOY_ID}&safra=${HARVEST_ID}`, dataset, {
        "POST /contracts": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: aContract() } };
        },
      });
      await expect(page.getByRole("heading", { level: 1, name: "Novo contrato" })).toBeVisible();
      await expect(page.getByRole("combobox", { name: "Safra" })).toContainText(`${dataset.product} 2025/26`);
      await page.getByRole("combobox", { name: "Produtor" }).click();
      await page.getByRole("option").first().click();
      await continueTo(page, "Quantidade e preço");
      await page.getByRole("textbox", { name: "Quantidade" }).fill("500");
      await page.getByRole("radio", { name: "A fixar" }).check();
      await continueTo(page, "Pagamento");
      await page.getByRole("radio", { name: "Sobre rodas" }).check();
      await expect(
        page.getByText("Cada compra é feita ao preço da última lousa lançada mais R$ 0,00 por saca e paga no dia dela.").first(),
      ).toBeVisible();
      await continueTo(page, "Entrega");
      await page.getByRole("textbox", { name: "Até" }).fill("30/04/2099");
      await expectAccessible(page);
      await continueTo(page, "Corretor (opcional)");
      await page.getByRole("button", { name: "Cadastrar contrato" }).click();
      await expect.poll(() => body).not.toBeNull();
      expect(body).toMatchObject({
        kind: "purchase",
        pricing: "to_be_fixed",
        premium: 0,
        payment_modality: "on_delivery",
        quantity: sacks(500),
        harvest_id: HARVEST_ID,
      });
      expect(body).not.toHaveProperty("number");
    });

    test("edits a contract with the locked parts explained", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}/editar`, dataset);
      await expect(page.getByRole("heading", { level: 1, name: `Contrato de venda · ${dataset.partner}` })).toBeVisible();
      await expect(page.getByText("Não podem mudar depois do cadastro.")).toBeVisible();
      await expect(page.getByText("Já há entregas, fixações ou ligações neste contrato.")).toBeVisible();
      await expectAccessible(page);
    });
  });
}
