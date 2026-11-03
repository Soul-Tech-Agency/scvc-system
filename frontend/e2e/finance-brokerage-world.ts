import { expect, type Page } from "@playwright/test";

import {
  BROKER_ID,
  BROKERAGE_ID,
  BROKER_TITLE_ID,
  SALE_CONTRACT_ID,
  aBrokerage,
  aCommission,
  aContract,
  aQualityItem,
  aQualityStandard,
  aSaleContract,
  sacks,
} from "@/features/finance/test/factories";
import { aCompany, aPartner, pageOf } from "@/test/factories";

import { baseHandlers, open, worldOf, type Dataset, type World } from "./finance-commerce-world";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, storeActiveCompany, type Handlers } from "./support/mock-api";
import { sessionEndsOnUnauthorized } from "./support/session-ends";

export const BROKER_SHORT = "Vinicius";
export const BROKER_LONG = "Corretora de Grãos e Agenciamento de Negócios Rurais Vinicius Ltda";
export const BROKER_UNBROKEN = "CorretoraDeGraosEAgenciamentoDeNegociosRuraisViniciusEFilhosLtda";

export type BrokerDataset = Dataset & { broker?: string };

export const UNBROKEN_BROKER: BrokerDataset = {
  name: "an unbroken broker",
  partner: "Ana",
  product: "Soja",
  notes: "Entrega no galpão.",
  broker: BROKER_UNBROKEN,
};

export function brokerNameOf(dataset: BrokerDataset): string {
  return dataset.broker ?? (dataset.partner.length > 20 ? BROKER_LONG : BROKER_SHORT);
}

export const NETWORK_TEXT = "Sem conexão com o servidor. Confira a internet e tente de novo.";
export const INTERNAL_TEXT = "Erro interno. Tente novamente.";

export const NEXT_SALE_NUMBER = "004/2026";

export function brokeredSale(world: World, overrides: Parameters<typeof aSaleContract>[0] = {}) {
  return aSaleContract({
    ...world.names,
    partner_name: world.d.partner,
    number: "004/2026",
    pricing: "fixed",
    price_per_sack: 6_500,
    payment_modality: "on_delivery",
    payment_term_days: null,
    notes: world.d.notes,
    delivered: sacks(600),
    covered: sacks(500),
    uncovered: sacks(9_500),
    margin_per_sack: 500,
    margin_total: 250_000,
    margin_partial: false,
    average_linked_price: 6_000,
    brokerage: aBrokerage({ broker_name: brokerNameOf(world.d) }),
    commission_per_sack: 10,
    margin_after_commission_per_sack: 490,
    margin_after_commission_total: 245_000,
    quality_items: [
      aQualityItem(),
      aQualityItem({
        position: 2,
        name: "Insetos vivos",
        limit: { kind: "yes_no", value: null, unit: null, allowed: false, text: null },
      }),
      aQualityItem({
        position: 3,
        name: "Tipo de produto",
        limit: { kind: "text", value: null, unit: null, allowed: null, text: "Declarado Intacta" },
      }),
    ],
    ...overrides,
  });
}

export function numberedPurchase(world: World) {
  return aContract({
    ...world.names,
    id: "01960000-0000-7000-8000-0000000009f1",
    partner_name: world.d.partner,
    number: "012/2026",
  });
}

export function unnumbered(world: World) {
  return aContract({ ...world.names, id: "01960000-0000-7000-8000-0000000009f2", partner_name: world.d.partner, number: null });
}

export function nextNumberReads(world: World, number = NEXT_SALE_NUMBER): Handlers {
  return {
    "GET /contracts/*": (_request, [segment]) =>
      segment === "next-number"
        ? { status: 200, body: { data: { number } } }
        : { status: 200, body: { data: world.contracts.find((row) => row.id === segment) ?? world.saleFixar } },
  };
}

export function contractReads(world: World, sale = brokeredSale(world), number = NEXT_SALE_NUMBER): Handlers {
  const rows = [sale, numberedPurchase(world), unnumbered(world), ...world.contracts];
  return {
    "GET /contracts/*": (_request, [segment]) =>
      segment === "next-number"
        ? { status: 200, body: { data: { number } } }
        : { status: 200, body: { data: rows.find((row) => row.id === segment) ?? sale } },
    "GET /contracts": (request) => {
      const query = new URL(request.url()).searchParams;
      const kind = query.get("kind");
      const wanted = query.get("number");
      const found = rows.filter((row) => (kind ? row.kind === kind : true) && (wanted ? row.number === wanted : true));
      return { status: 200, body: pageOf(found, 20) };
    },
    "GET /partners": () => ({
      status: 200,
      body: pageOf([
        aPartner({ id: "01960000-0000-7000-8000-0000000000b3", name: world.d.partner, types: ["producer"] }),
        aPartner({ id: "01960000-0000-7000-8000-0000000000b4", name: `${world.d.partner} Filial`, types: ["customer"] }),
        aPartner({ id: BROKER_ID, name: brokerNameOf(world.d), types: ["broker"] }),
      ]),
    }),
    "GET /partners/*": (_request, [partnerId]) => ({
      status: 200,
      body: {
        data: aPartner({
          id: partnerId,
          name:
            partnerId === BROKER_ID
              ? brokerNameOf(world.d)
              : partnerId === "01960000-0000-7000-8000-0000000000b4"
                ? `${world.d.partner} Filial`
                : world.d.partner,
          types: partnerId === BROKER_ID ? ["broker"] : ["producer"],
        }),
      },
    }),
    "GET /quality-standards": () => ({ status: 200, body: pageOf([standardOf(world)]) }),
    "GET /quality-standards/*": (_request, [productId]) =>
      productId === standardOf(world).product_id
        ? { status: 200, body: { data: standardOf(world) } }
        : { status: 404, body: { error: { code: "not_found", message: "Registro não encontrado.", field: null } } },
    "PATCH /contracts/*": () => ({ status: 200, body: { data: sale } }),
    "POST /contracts": () => ({ status: 201, body: { data: sale } }),
  };
}

export function standardOf(world: World) {
  return aQualityStandard({ product_id: "01960000-0000-7000-8000-0000000000d1", product_name: world.d.product });
}

export function commissionRows(world: World) {
  const name = brokerNameOf(world.d);
  const contract = { contract_partner_name: world.d.partner, product_name: world.d.product, harvest_name: world.harvest.name };
  return [
    aCommission({ ...contract, broker_name: name }),
    aCommission({
      ...contract,
      id: "01960000-0000-7000-8000-0000000004b2",
      broker_name: name,
      earned_on: "2026-03-14",
      value: 4_575,
    }),
    aCommission({
      ...contract,
      id: "01960000-0000-7000-8000-0000000004b3",
      broker_name: "Marcos",
      contract_number: null,
      contract_id: "01960000-0000-7000-8000-0000000002a1",
      rate: { kind: "percentage", value: "0.50" },
      value: null,
      status: "pending",
      earned_on: "2026-03-20",
      due_on: null,
      title_id: null,
      title_status: null,
    }),
    aCommission({
      ...contract,
      id: "01960000-0000-7000-8000-0000000004b4",
      broker_name: name,
      status: "reverted",
      earned_on: "2026-03-25",
      title_status: "settled",
    }),
  ];
}

export const COMMISSION_TOTALS = { earned: 9_575, without_due_date: 0, open: 9_575, settled: 0 };

export function brokerageHandlers(
  world: World,
  extra: Handlers = {},
  sale: ReturnType<typeof brokeredSale> = brokeredSale(world),
): Handlers {
  return {
    ...contractReads(world, sale),
    "GET /commissions": () => ({
      status: 200,
      body: {
        data: commissionRows(world),
        meta: { page: 1, per_page: 20, total: 4, totals: COMMISSION_TOTALS },
      },
    }),
    ...extra,
  };
}

export function baseWithBrokerage(world: World, extra: Handlers = {}): Handlers {
  return baseHandlers(world, brokerageHandlers(world, extra));
}

export type BrokerageOptions = {
  extra?: Handlers | ((world: World) => Handlers);
  sale?: (world: World) => ReturnType<typeof brokeredSale>;
  company?: ReturnType<typeof aCompany>;
};

export async function openBrokerage(page: Page, path: string, dataset: Dataset, options: BrokerageOptions = {}) {
  return open(
    page,
    path,
    dataset,
    (world) =>
      brokerageHandlers(
        world,
        typeof options.extra === "function" ? options.extra(world) : (options.extra ?? {}),
        options.sale ? options.sale(world) : brokeredSale(world),
      ),
    options.company ? { company: options.company } : {},
  );
}

export async function openSessionEnding(page: Page, path: string, dataset: Dataset, extra: Handlers = {}) {
  const world = worldOf(dataset);
  await storeActiveCompany(page, owner.id);
  await mockApi(page, sessionEndsOnUnauthorized(baseWithBrokerage(world, extra)));
  await page.goto(path);
  await waitForHydration(page);
  return world;
}

// Sale contracts have an optional barter step between Pagamento and Entrega.
const BARTER_STEP = "Troca por insumos (opcional)";

export async function continueTo(page: Page, step: string): Promise<void> {
  await page.getByRole("button", { name: "Continuar" }).click();
  await expect(page.getByRole("heading", { level: 2, name: step })).toBeVisible();
}

export async function walkToExtras(page: Page, kind: "Venda" | "Compra", harvest: string): Promise<void> {
  await page.getByRole("radio", { name: kind }).check();
  await page.getByRole("combobox", { name: kind === "Venda" ? "Comprador" : "Produtor" }).click();
  await page.getByRole("option").first().click();
  await page.getByRole("combobox", { name: "Produto", exact: true }).click();
  await page.getByRole("option").first().click();
  await expect(page.getByRole("combobox", { name: "Safra" })).toContainText(harvest);
  await continueTo(page, "Quantidade e preço");
  await page.getByRole("textbox", { name: "Quantidade" }).fill("500");
  await page.getByRole("textbox", { name: /^Preço por saca/ }).fill("65,00");
  await continueTo(page, "Pagamento");
  await page.getByRole("radio", { name: "Sobre rodas" }).check();
  if (kind === "Venda") await continueTo(page, BARTER_STEP);
  await continueTo(page, "Entrega");
  await continueTo(page, kind === "Venda" ? "Corretor e classificação (opcional)" : "Corretor (opcional)");
}

export async function walkToPayment(page: Page, harvest: string): Promise<void> {
  await page.getByRole("radio", { name: "Venda" }).check();
  await page.getByRole("combobox", { name: "Comprador" }).click();
  await page.getByRole("option").first().click();
  await page.getByRole("combobox", { name: "Produto", exact: true }).click();
  await page.getByRole("option").first().click();
  await expect(page.getByRole("combobox", { name: "Safra" })).toContainText(harvest);
  await continueTo(page, "Quantidade e preço");
  await page.getByRole("textbox", { name: "Quantidade" }).fill("500");
  await page.getByRole("radio", { name: "A fixar" }).check();
  await continueTo(page, "Pagamento");
}

export async function walkToDelivery(page: Page, harvest: string): Promise<void> {
  await page.getByRole("radio", { name: "Venda" }).check();
  await page.getByRole("combobox", { name: "Comprador" }).click();
  await page.getByRole("option").first().click();
  await page.getByRole("combobox", { name: "Produto", exact: true }).click();
  await page.getByRole("option").first().click();
  await expect(page.getByRole("combobox", { name: "Safra" })).toContainText(harvest);
  await continueTo(page, "Quantidade e preço");
  await page.getByRole("textbox", { name: "Quantidade" }).fill("500");
  await page.getByRole("textbox", { name: /^Preço por saca/ }).fill("65,00");
  await continueTo(page, "Pagamento");
  await page.getByRole("radio", { name: "Sobre rodas" }).check();
  await continueTo(page, BARTER_STEP);
  await continueTo(page, "Entrega");
}

export { BROKERAGE_ID, BROKER_ID, BROKER_TITLE_ID, SALE_CONTRACT_ID };
