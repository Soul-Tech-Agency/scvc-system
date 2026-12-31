import { expect, test, type Page } from "@playwright/test";

import { randomCpf, randomMobile } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG } from "./support/real-backend";
import {
  api,
  checkAccessible,
  dayInBrasilia,
  grain,
  monthsAgo,
  newPartner,
  newWorld,
  picture,
  sacks,
  type World,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";

type Balance = { product_id: string; owner_id: string | null; quantity: number };
type Alias = { id: string; external_id: string };
type Ticket = {
  id: string;
  stock_status: string;
  gross_weight_kg: number;
  manual?: { approval?: { status: string; version: number } | null } | null;
};

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function send(world: World, method: "post" | "put", path: string, data: unknown): Promise<void> {
  const response = await world.request[method](`${API_URL}${path}`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
    data,
  });
  expect(response.ok(), `${method} ${path}: ${await response.text()}`).toBe(true);
}

const balances = async (world: World, productId: string) =>
  (await api<Balance[]>(world, "get", "/stock-balances?per_page=100")).filter((row) => row.product_id === productId);

const total = async (world: World, productId: string) =>
  (await balances(world, productId)).reduce((sum, row) => sum + row.quantity, 0);

const ticketOf = (world: World, id: string) => api<Ticket>(world, "get", `/tickets/${id}`);

// Linked aliases reach the stock only on the next every-minute job.
async function posted(world: World, id: string): Promise<void> {
  await expect.poll(async () => (await ticketOf(world, id)).stock_status, { timeout: 150_000 }).toBe("posted");
}

async function resendHeld(world: World, data: unknown): Promise<void> {
  const response = await world.request.post(`${API_URL}/tickets`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
    data,
  });
  expect(response.status(), await response.text()).toBe(409);
  expect(await response.json()).toMatchObject({ error: { code: "ticket_in_stock" } });
}

async function scaleOf(world: World) {
  const { id } = await api<{ id: string }>(world, "post", "/scales", {
    name: "Balança E2E",
    responsible_user_id: world.userId,
  });
  return id;
}

function reading(scaleId: string, code: string, product: string, data: Record<string, unknown> = {}) {
  return {
    scale_id: scaleId,
    external_id: code,
    scale_code: code,
    direction: "inbound",
    tare_weight_kg: 10_000,
    gross_weight_kg: 30_000,
    first_weighing_at: new Date(Date.now() - 7_200_000).toISOString(),
    second_weighing_at: new Date(Date.now() - 3_600_000).toISOString(),
    product: { external_id: product, name: `PRODUTO ${product}` },
    participants: [{ partner_type: "producer", external_id: "1", name: "ESTOQUE PROPRIO" }],
    ...data,
  };
}

async function link(world: World, products: Record<string, string>): Promise<void> {
  for (const alias of await api<Alias[]>(world, "get", "/product-aliases?per_page=100")) {
    await api(world, "patch", `/product-aliases/${alias.id}`, { product_id: products[alias.external_id] });
  }
  const [own] = await api<Alias[]>(world, "get", "/participant-aliases?per_page=100");
  await api(world, "patch", `/participant-aliases/${own.id}`, { own_stock: true });
}

test("fills the farm's harvest from the grain merchant's ticket and shows the grain the merchant holds", async ({
  page,
}) => {
  test.setTimeout(300_000);
  const merchant = await newWorld(page, "vinculo");
  const soy = await grain(merchant);
  const document = randomCpf();
  const company = await api<{ id: string }>(merchant, "post", "/companies", {
    name: "Fazenda E2E Vinculada",
    document,
    kind: "farm",
  });
  const farm: World = { ...merchant, companyId: company.id };
  const partner = await api<{ id: string }>(merchant, "post", "/partners", {
    name: "Fazenda no cadastro E2E",
    document,
    phone: `+55${randomMobile()}`,
    types: ["producer"],
  });
  await api(merchant, "post", "/company-links", { farm_company_id: company.id, partner_id: partner.id });
  const weighed = await api<{ id: string; scale_code: string }>(merchant, "post", "/manual-tickets", {
    direction: "inbound",
    product_id: soy.productId,
    partners: { producer: partner.id },
    gross_weight_kg: 40_000,
    tare_weight_kg: 10_000,
    second_weighing_at: new Date(Date.now() - 60_000).toISOString(),
    tractor_plate: "ABC1D23",
  });
  const { manual } = await ticketOf(merchant, weighed.id);
  if (manual?.approval?.status === "waiting") {
    await api(merchant, "post", `/manual-tickets/${weighed.id}/approve`, { version: manual.approval.version }, 200);
  }
  await posted(merchant, weighed.id);

  const farmSoy = await grain(farm);
  const property = await api<{ id: string }>(farm, "post", "/properties", { name: "Sítio E2E" });
  const field = await api<{ id: string }>(farm, "post", "/fields", {
    name: "Talhão E2E",
    property_id: property.id,
    area_m2: 1_000_000,
  });
  const planting = await api<{ id: string }>(farm, "post", "/plantings", {
    field_id: field.id,
    harvest_id: farmSoy.harvestId,
    planted_area_m2: 1_000_000,
  });
  await page.addInitScript((id) => {
    window.localStorage.setItem("active_company_id", id);
    window.sessionStorage.setItem("active_company_id", id);
  }, company.id);

  await open(page, `/lavoura/colheitas/nova?plantio=${planting.id}`);
  await expect(page.getByRole("heading", { name: "A carga" })).toBeVisible();
  await expect(page.getByText(/Talhão E2E/).first()).toBeVisible();
  await page.getByRole("button", { name: "Escolher ticket da cerealista" }).click();
  const dialog = page.getByRole("dialog", { name: "Escolher ticket da cerealista" });
  const choice = dialog.getByRole("button", { name: new RegExp(`Ticket ${weighed.scale_code} ·`) });
  await expect(choice).toContainText("30.000");
  await checkAccessible(page);
  await choice.click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole("textbox", { name: "Peso final" })).toHaveValue(/30\.?000/);
  await page.getByRole("button", { name: "Registrar colheita", exact: true }).click();

  await expect
    .poll(async () => api<unknown[]>(farm, "get", "/harvest-records?per_page=100"), { timeout: 30_000 })
    .toEqual([
      expect.objectContaining({ net_grams: 30_000_000, final_grams: 30_000_000, ticket_code: weighed.scale_code }),
    ]);

  await open(page, `/comercial/posicao-da-safra?safra=${farmSoy.harvestId}`);
  const section = page.getByRole("region", { name: "Saldo na cerealista" });
  await expect(section).toContainText(/500(,00)?\s*sc/);
  await checkAccessible(page);
  await picture(page, "u-01-saldo-na-cerealista");
  expect(await balances(merchant, soy.productId)).toEqual([
    expect.objectContaining({ owner_id: partner.id, quantity: sacks(500) }),
  ]);

  const taken = await api<{ id: string }>(merchant, "post", "/movements", {
    kind: "exit",
    reason: "Teste de navegador",
    lines: [{ product_id: soy.productId, harvest_id: soy.harvestId, owner_id: partner.id, quantity: sacks(100) }],
  });
  const left = page.getByRole("region", { name: "Cerealista E2E Publicação" });
  await open(page, "/estoque/saidas-na-cerealista");
  await expect(left).toContainText(/Soja E2ERetirada sem ticket6\.000\s*kg \(100,00\s*sc\)/);
  await expect(left).toContainText("Total do período: Soja E2E");
  await checkAccessible(page);
  await picture(page, "u-01-saidas-na-cerealista");

  await api(merchant, "post", `/movements/${taken.id}/reverse`, { reason: "Teste de navegador" }, 200);
  await open(page, "/estoque/saidas-na-cerealista");
  await expect(left).toContainText("Desfeita");
  await expect(left).not.toContainText("Total do período");
});

test("holds what the scale changed or removed until a person decides", async ({ page }) => {
  test.setTimeout(600_000);
  const world = await newWorld(page, "revisar");
  const soy = await grain(world);
  const scaleId = await scaleOf(world);
  const kept = reading(scaleId, "7001", "1");
  const accepted = reading(scaleId, "7002", "1");
  const removed = reading(scaleId, "7003", "1");
  const sent: string[] = [];
  for (const ticket of [kept, accepted, removed]) {
    sent.push((await api<{ id: string }>(world, "post", "/tickets", ticket)).id);
  }
  await link(world, { "1": soy.productId });
  for (const id of sent) await posted(world, id);
  expect(await total(world, soy.productId)).toBe(60_000_000);

  await resendHeld(world, { ...kept, gross_weight_kg: 32_000 });
  await resendHeld(world, { ...accepted, gross_weight_kg: 35_000 });
  await send(world, "put", `/scales/${scaleId}/tickets/7003/presence`, {
    present: false,
    observed_at: new Date(Date.now() - 1_000).toISOString(),
  });

  const keep = page.getByRole("button", { name: "Manter como está: ticket 7001", exact: true });
  await expect(async () => {
    await open(page, "/balanca/revisao?aba=alteracoes");
    await expect(keep).toBeVisible({ timeout: 10_000 });
    await expect(page.getByRole("button", { name: "Aceitar: ticket 7002", exact: true })).toBeVisible({
      timeout: 2_000,
    });
  }).toPass({ timeout: 200_000, intervals: [10_000] });
  expect(await total(world, soy.productId)).toBe(60_000_000);
  await checkAccessible(page);
  await picture(page, "u-02-alteracoes-para-revisar");

  await keep.click();
  const keeping = page.getByRole("alertdialog", { name: "Manter o ticket 7001 como está?" });
  await keeping.getByRole("textbox", { name: "Motivo" }).fill("Peso do sistema conferido");
  await keeping.getByRole("button", { name: "Manter como está", exact: true }).click();
  await expect(keeping).toHaveCount(0);
  await expect(keep).toHaveCount(0);
  expect((await ticketOf(world, sent[0])).gross_weight_kg).toBe(30_000);
  expect(await total(world, soy.productId)).toBe(60_000_000);

  await page.getByRole("button", { name: "Aceitar: ticket 7002", exact: true }).click();
  const accepting = page.getByRole("alertdialog", { name: "Aceitar a alteração da balança no ticket 7002?" });
  await accepting.getByRole("textbox", { name: "Motivo" }).fill("Balança refez a pesagem");
  await accepting.getByRole("button", { name: "Aceitar", exact: true }).click();
  await expect(accepting).toHaveCount(0);
  await expect.poll(() => total(world, soy.productId), { timeout: 90_000 }).toBe(65_000_000);

  await open(page, "/balanca/revisao?aba=exclusoes");
  await expect(page.getByRole("button", { name: "Aceitar: ticket 7003", exact: true })).toBeVisible();
  expect((await ticketOf(world, sent[2])).stock_status).toBe("posted");
  await checkAccessible(page);
  await picture(page, "u-03-exclusao-para-revisar");
});

test("marks the heavy ticket and the ones with one discount or none, all of them in the stock", async ({ page }) => {
  test.setTimeout(360_000);
  const world = await newWorld(page, "marcas");
  const soy = await grain(world);
  const corn = await api<{ id: string }>(world, "post", "/products", {
    name: "Milho E2E",
    category: "grain",
    subcategory: "corn",
    unit: "kilogram",
  });
  await api(world, "post", "/harvests", {
    name: "Milho E2E",
    crop: "corn",
    starts_on: dayInBrasilia(-200),
    ends_on: dayInBrasilia(100),
  });
  const scaleId = await scaleOf(world);
  const moisture = { external_id: "1", name: "Umidade", discount_percentage: "2.0", weight_kg: "400" };
  const impurity = { external_id: "2", name: "Impureza", discount_percentage: "1.0", weight_kg: "200" };
  const tickets = [
    reading(scaleId, "8001", "1", {
      gross_weight_kg: 60_000,
      tare_weight_kg: 40_000,
      discounts: [moisture, impurity],
    }),
    reading(scaleId, "8002", "1", { discounts: [moisture] }),
    reading(scaleId, "8003", "2"),
  ];
  const sent: string[] = [];
  for (const ticket of tickets) sent.push((await api<{ id: string }>(world, "post", "/tickets", ticket)).id);
  await link(world, { "1": soy.productId, "2": corn.id });
  for (const id of sent) await posted(world, id);
  expect(await total(world, soy.productId)).toBe(39_000_000);
  expect(await total(world, corn.id)).toBe(20_000_000);

  const marks = [
    "O peso bruto é de 60.000 kg ou mais.",
    "Este ticket tem só um tipo de desconto. Confira se não faltou outro.",
    "Este ticket não tem nenhum desconto. Confira se não faltou.",
  ];
  for (const [index, id] of sent.entries()) {
    await open(page, `/balanca/tickets/${id}`);
    await expect(page.getByText(marks[index])).toBeVisible();
    for (const other of marks.filter((mark) => mark !== marks[index])) {
      await expect(page.getByText(other)).toHaveCount(0);
    }
    await checkAccessible(page);
    await picture(page, `u-04-marca-${index + 1}`);
  }
});

test("withholds nothing without the producer's note and makes the guide when the answer changes", async ({
  page,
}) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "semnota");
  const government = await newPartner(world, "Governo E2E Inventado", "supplier");
  await api(world, "post", "/withholding-taxes", {
    name: "Funrural",
    rate: "1.63",
    withheld_by_default: true,
    active: true,
    payee_id: government.id,
    due_day: 20,
  });
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  await api(world, "post", "/movements", {
    kind: "entry",
    lines: [{ ...line, owner_id: producer.id, quantity: sacks(200) }],
  });
  await api(world, "post", "/board-prices", { product_id: soy.productId, price_per_sack: 12_000 });
  const { id } = await api<{ id: string }>(world, "post", "/purchases", {
    ...line,
    producer_id: producer.id,
    quantity: sacks(200),
    purchased_on: dayInBrasilia(),
    spot_price: {},
    producer_note: "without_note",
  });
  const purchase = () =>
    api<{ stock_movement_id: string | null; withheld_value: number | null; net_value: number | null }>(
      world,
      "get",
      `/purchases/${id}`,
    );
  await expect.poll(async () => (await purchase()).stock_movement_id, { timeout: 30_000 }).not.toBeNull();
  const guide = async () =>
    (await api<{ amount: number }[]>(world, "get", `/titles?kind=payable&partner_id=${government.id}&per_page=100`)).map(
      (title) => title.amount,
    );

  await open(page, `/comercial/compras/${id}`);
  await expect(page.getByText("Não tem nota", { exact: true })).toBeVisible();
  await expect(page.getByText("Mês do imposto", { exact: true })).toHaveCount(0);
  expect((await purchase()).withheld_value ?? 0).toBe(0);
  expect(await guide()).toEqual([]);

  await page.getByRole("link", { name: "Mudar a resposta" }).click();
  await page.getByRole("radio", { name: "Sim, tem nota" }).check();
  await checkAccessible(page);
  await page.getByRole("button", { name: "Salvar", exact: true }).click();

  await expect.poll(guide, { timeout: 30_000 }).toEqual([39_120]);
  expect(await purchase()).toMatchObject({ withheld_value: 39_120, net_value: 2_360_880 });
  await open(page, `/comercial/compras/${id}`);
  await expect(page.getByText("Mês do imposto", { exact: true })).toBeVisible();
  await expect(page.getByText("O imposto vai para a conta do governo do mês. A companhia retém e paga.")).toBeVisible();
  const month = monthsAgo(0);
  const [year, number] = month.split("-").map(Number);
  const lastDay = new Date(Date.UTC(year, number, 0)).getUTCDate();
  await open(page, `/financeiro/impostos-retidos?periodo=personalizado&de=${month}-01&ate=${month}-${lastDay}`);
  await expect(page.getByRole("table", { name: "Totais do período por imposto" })).toContainText("R$ 391,20");
  await checkAccessible(page);
  await picture(page, "u-05-guia-depois-da-nota");
});

test("forecasts the lowest balance from the bills to pay and to receive", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await newWorld(page, "previsao");
  await api(world, "post", "/accounts", {
    name: "Caixa E2E",
    kind: "cash",
    opening_balance: 1_000_000,
    opening_on: dayInBrasilia(-1),
  });
  const categories = await api<{ id: string; name: string }[]>(world, "get", "/categories?per_page=100");
  const partner = await newPartner(world, "Parceiro E2E", "supplier");
  const bill = async (kind: string, category: string, days: number, amount: number) =>
    api(world, "post", "/titles", {
      kind,
      partner_id: partner.id,
      description: `Conta E2E ${category}`,
      category_id: categories.find((each) => each.name === category)?.id,
      installments: [{ due_on: dayInBrasilia(days), amount }],
    });
  await bill("payable", "Energia", 5, 1_800_000);
  await bill("receivable", "Outras receitas", 10, 500_000);

  await open(page, "/financeiro/previsao");
  await expect(page.getByRole("region", { name: "Resumo da previsão" })).toContainText(
    /Saldo de hoje.*10\.000,00.*Menor saldo previsto.*8\.000,00.*Saldo no fim da previsão.*3\.000,00/,
  );
  await expect(page.getByText("Pelo que está lançado, vai faltar dinheiro neste prazo.")).toBeVisible();
  await checkAccessible(page);
  await picture(page, "u-06-previsao-do-caixa");
  const forecast = await api<{ balance: number; lowest_balance: number; lowest_on: string }>(
    world,
    "get",
    `/finance/cash-forecast?from=${dayInBrasilia()}&to=${dayInBrasilia(29)}&group=day`,
  );
  expect(forecast).toMatchObject({ balance: 1_000_000, lowest_balance: -800_000, lowest_on: dayInBrasilia(5) });
});
