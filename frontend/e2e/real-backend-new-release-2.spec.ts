import { expect, test, type Page } from "@playwright/test";

import { randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { answerNote } from "./support/producer-note";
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

type Title = { id: string; status: string; amount: number; open_amount: number; counterpart_company_name: string | null };
type Purchase = {
  id: string;
  status: string;
  quantity: number;
  title_id: string | null;
  stock_movement_id: string | null;
  producer_note: string | null;
};
type Commission = { contract_id: string; status: string; value: number | null; title_id: string | null };

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function choose(page: Page, field: string | RegExp, option: RegExp, exact = false): Promise<void> {
  await page.getByRole("combobox", { name: field, exact }).click();
  await page.getByRole("option", { name: option }).click();
  await expect(page.getByRole("listbox")).toHaveCount(0);
}

const title = (world: World, id: string) => api<Title>(world, "get", `/titles/${id}`);
const titles = (world: World, query: string) => api<Title[]>(world, "get", `/titles?${query}&per_page=100`);
const account = (world: World, name: string) =>
  api<{ id: string }>(world, "post", "/accounts", {
    name,
    kind: "cash",
    opening_balance: 0,
    opening_on: dayInBrasilia(-30),
  });
const balance = async (world: World, id: string) =>
  (await api<{ balance: number }>(world, "get", `/accounts/${id}`)).balance;
const purchases = (world: World) => api<Purchase[]>(world, "get", "/purchases?per_page=100");

async function status(world: World, path: string): Promise<number> {
  const response = await world.request.get(`${API_URL}${path}`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
  });
  return response.status();
}

async function withholding(world: World) {
  const government = await newPartner(world, "Governo E2E Inventado", "supplier");
  await api(world, "post", "/withholding-taxes", {
    name: "Funrural",
    rate: "1.63",
    withheld_by_default: true,
    active: true,
    payee_id: government.id,
    due_day: 20,
  });
  return government.id;
}

async function producerGrain(world: World, quantity: number) {
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  await api(world, "post", "/movements", { kind: "entry", lines: [{ ...line, owner_id: producer.id, quantity }] });
  return { ...line, producer_id: producer.id };
}

async function bought(world: World, purchase: Record<string, unknown>): Promise<string> {
  const { id } = await api<{ id: string }>(world, "post", "/purchases", {
    purchased_on: dayInBrasilia(),
    producer_note: "with_note",
    ...purchase,
  });
  await moved(world, id);
  return id;
}

async function moved(world: World, purchaseId: string): Promise<void> {
  await expect
    .poll(
      async () => (await api<Purchase>(world, "get", `/purchases/${purchaseId}`)).stock_movement_id !== null,
      { timeout: 30_000 },
    )
    .toBe(true);
}

async function undoPurchase(page: Page, world: World, purchaseId: string): Promise<void> {
  await open(page, `/comercial/compras/${purchaseId}`);
  await page.getByRole("button", { name: "Mais ações" }).click();
  await page.getByRole("menuitem", { name: "Estornar compra" }).click();
  const dialog = page.getByRole("alertdialog", { name: "Estornar a compra de Soja E2E?" });
  await checkAccessible(page);
  await dialog.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada por engano");
  await dialog.getByRole("button", { name: "Estornar", exact: true }).click();
  await expect(page.getByText("Compra estornada.")).toBeVisible();
  await expect
    .poll(async () => (await api<Purchase>(world, "get", `/purchases/${purchaseId}`)).status, { timeout: 30_000 })
    .toBe("canceled");
}

test("withholds the tax from a purchase with the producer's note and takes it out of the guide when undone", async ({
  page,
}) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "guia");
  const government = await withholding(world);
  const line = await producerGrain(world, sacks(400));
  await api(world, "post", "/board-prices", { product_id: line.product_id, price_per_sack: 12_000 });

  await open(page, "/comercial/compras/nova");
  await choose(page, "Produtor", /^Produtor E2E/);
  await choose(page, "Produto", /^Soja E2E/, true);
  await choose(page, "Safra", /^Safra E2E/);
  await page.getByRole("textbox", { name: "Quantidade" }).fill("200");
  await answerNote(page);
  await expect(page.getByText(/^Lousa usada: R\$/)).toBeVisible();
  await checkAccessible(page);
  await picture(page, "r2-01-compra-com-nota");
  await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
  await expect.poll(async () => (await purchases(world)).length, { timeout: 30_000 }).toBe(1);
  const [first] = await purchases(world);
  expect(first).toMatchObject({ quantity: sacks(200), producer_note: "with_note" });
  await moved(world, first.id);

  const payable = async () => {
    const { title_id } = await api<Purchase>(world, "get", `/purchases/${first.id}`);
    return title_id ? (await title(world, title_id)).amount : null;
  };
  await expect.poll(payable, { timeout: 30_000 }).toBe(2_360_880);
  await open(page, `/comercial/compras/${first.id}`);
  await expect(page.getByText("Tem nota", { exact: true })).toBeVisible();

  await bought(world, { ...line, quantity: sacks(200), spot_price: {} });
  const guide = async () =>
    (await titles(world, `kind=payable&partner_id=${government}`)).map((row) => row.amount);
  await expect.poll(guide, { timeout: 30_000 }).toEqual([78_240]);

  const month = monthsAgo(0);
  const [year, number] = month.split("-").map(Number);
  const lastDay = new Date(Date.UTC(year, number, 0)).getUTCDate();
  const guidePage = `/financeiro/impostos-retidos?periodo=personalizado&de=${month}-01&ate=${month}-${lastDay}`;
  const totals = page.getByRole("table", { name: "Totais do período por imposto" });
  await open(page, guidePage);
  await expect(totals).toContainText("R$ 782,40");

  await undoPurchase(page, world, first.id);

  await expect.poll(guide, { timeout: 30_000 }).toEqual([39_120]);
  await open(page, guidePage);
  await expect(totals).toContainText("R$ 391,20");
  await checkAccessible(page);
  await picture(page, "r2-02-guia-depois-do-estorno");
});

test("settles the debt between two companies on both sides and reverses both", async ({ page }) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "duas");
  const created = await api<{ id: string }>(world, "post", "/companies", {
    name: "Fazenda E2E Parceira",
    document: randomCpf(),
    kind: "farm",
  });
  const other: World = { ...world, companyId: created.id };
  const theirs = await account(other, "Caixa Parceira");
  const ours = await account(world, "Caixa E2E");
  const link = await api<{ id: string }>(other, "post", "/sharing-links", { company_id: world.companyId });
  await api(other, "post", `/sharing-links/${link.id}/offers`, { account_id: theirs.id });
  const categories = await api<{ id: string; name: string }[]>(world, "get", "/categories?per_page=100");
  const bill = await api<{ id: string }>(world, "post", "/titles", {
    kind: "payable",
    description: "Peças do secador",
    category_id: categories.find((category) => category.name === "Energia")?.id,
    installments: [{ due_on: dayInBrasilia(10), amount: 50_000 }],
  });
  await api(world, "post", "/intercompany-payments", {
    title_id: bill.id,
    installment_number: 1,
    account_id: theirs.id,
    amount: 50_000,
    settled_on: dayInBrasilia(),
  });
  const owed = (await titles(world, "kind=payable")).find((row) => row.counterpart_company_name !== null);
  const due = (await titles(other, "kind=receivable")).find((row) => row.counterpart_company_name !== null);
  expect(owed?.open_amount).toBe(50_000);
  expect(due?.open_amount).toBe(50_000);
  const sides = async () => ({
    owed: (await title(world, owed!.id)).open_amount,
    due: (await title(other, due!.id)).open_amount,
    ours: await balance(world, ours.id),
    theirs: await balance(other, theirs.id),
  });

  await open(page, `/financeiro/contas-a-pagar/${owed!.id}`);
  await page.getByRole("button", { name: "Baixar nas duas companhias" }).click();
  const dialog = page.getByRole("dialog", { name: "Baixar nas duas companhias" });
  await dialog.getByRole("textbox", { name: "Valor" }).fill("500,00");
  await choose(page, /^Sai da conta/, /^Caixa E2E/);
  await choose(page, /^Entra na conta/, /^Caixa Parceira/);
  await checkAccessible(page);
  await picture(page, "r2-03-baixar-nas-duas");
  await dialog.getByRole("button", { name: "Baixar nas duas", exact: true }).click();
  await expect(page.getByText("Baixa registrada nas duas companhias.")).toBeVisible();
  expect(await sides()).toEqual({ owed: 0, due: 0, ours: -50_000, theirs: 0 });

  await page.getByRole("button", { name: /^Estornar a baixa/ }).click();
  const reversal = page.getByRole("alertdialog", { name: /nas duas companhias\?$/ });
  await reversal.getByRole("textbox", { name: "Motivo do estorno" }).fill("Pagamento lançado por engano");
  await checkAccessible(page);
  await reversal.getByRole("button", { name: "Estornar nas duas" }).click();
  await expect(page.getByText("Baixa estornada nas duas companhias.")).toBeVisible();
  expect(await sides()).toEqual({ owed: 50_000, due: 50_000, ours: 0, theirs: -50_000 });
});

test("pays the broker on the net value and owes him once when the load is undone and comes back", async ({ page }) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "corretor");
  await withholding(world);
  const line = await producerGrain(world, sacks(200));
  const broker = await newPartner(world, "Corretora E2E", "broker");
  const contract = await api<{ id: string }>(world, "post", "/contracts", {
    kind: "purchase",
    partner_id: line.producer_id,
    product_id: line.product_id,
    harvest_id: line.harvest_id,
    quantity: sacks(1000),
    pricing: "fixed",
    price_per_sack: 10_000,
    payment_modality: "on_delivery",
    delivery_from: dayInBrasilia(-20),
    delivery_until: dayInBrasilia(60),
    brokerage: {
      broker_id: broker.id,
      rate: { kind: "percentage", value: "2" },
      due_on: dayInBrasilia(30),
      on_net: true,
    },
  });
  const load = { ...line, quantity: sacks(200), contract: { contract_id: contract.id } };
  const first = await bought(world, load);
  const commissions = async () =>
    (await api<Commission[]>(world, "get", `/commissions?contract_id=${contract.id}&per_page=100`)).map(
      ({ status, value }) => ({ status, value }),
    );
  const bills = () => titles(world, "kind=payable&origin=brokerage");
  await expect.poll(commissions, { timeout: 30_000 }).toEqual([{ status: "earned", value: 39_348 }]);
  await expect.poll(async () => (await bills()).map((row) => row.amount), { timeout: 30_000 }).toEqual([39_348]);
  const [owed] = await bills();

  const till = await account(world, "Caixa E2E");
  const payment = await api<{ id: string }>(world, "post", "/settlements", {
    title_id: owed.id,
    installment_number: 1,
    account_id: till.id,
    amount: 39_348,
    settled_on: dayInBrasilia(),
  });
  expect((await title(world, owed.id)).open_amount).toBe(0);

  await undoPurchase(page, world, first);
  await expect.poll(commissions, { timeout: 30_000 }).toEqual([{ status: "reverted", value: 39_348 }]);

  const reversed = await world.request.delete(`${API_URL}/settlements/${payment.id}`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
    data: { reason: "Pagamento lançado por engano" },
  });
  expect(reversed.ok(), await reversed.text()).toBe(true);
  await expect.poll(() => status(world, `/titles/${owed.id}`), { timeout: 30_000 }).toBe(404);
  expect(await balance(world, till.id)).toBe(0);

  await bought(world, load);
  await expect
    .poll(async () => (await bills()).map(({ amount, open_amount }) => ({ amount, open_amount })), { timeout: 30_000 })
    .toEqual([{ amount: 39_348, open_amount: 39_348 }]);
  await open(page, `/financeiro/comissoes?contrato=${contract.id}&periodo=todos`);
  await expect(page.getByText("R$ 393,48").locator("visible=true").first()).toBeVisible();
  await checkAccessible(page);
  await picture(page, "r2-04-comissao-sobre-o-liquido");
});

function goodFriday(year: number): string {
  const a = year % 19;
  const b = Math.floor(year / 100);
  const c = year % 100;
  const h = (19 * a + b - Math.floor(b / 4) - Math.floor((b - Math.floor((b + 8) / 25) + 1) / 3) + 15) % 30;
  const l = (32 + 2 * (b % 4) + 2 * Math.floor(c / 4) - h - (c % 4)) % 7;
  const m = Math.floor((a + 11 * h + 22 * l) / 451);
  const easter = Date.UTC(year, Math.floor((h + l - 7 * m + 114) / 31) - 1, ((h + l - 7 * m + 114) % 31) + 1);
  return new Date(easter - 2 * 86_400_000).toISOString().slice(0, 10);
}

function workdays(month: string): string[] {
  const [year, number] = month.split("-").map(Number);
  const holidays = ["01-01", "04-21", "05-01", "09-07", "10-12", "11-02", "11-15", "11-20", "12-25"].map(
    (day) => `${year}-${day}`,
  );
  holidays.push(goodFriday(year));
  return Array.from({ length: new Date(Date.UTC(year, number, 0)).getUTCDate() }, (_, index) =>
    new Date(Date.UTC(year, number - 1, index + 1)),
  )
    .filter((day) => day.getUTCDay() >= 1 && day.getUTCDay() <= 5)
    .map((day) => day.toISOString().slice(0, 10))
    .filter((day) => !holidays.includes(day));
}

test("shows the day of absence in last month's difference and closes the month with it", async ({ page }) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "previstas");
  const partner = await newPartner(world, "Ajudante Inventado", "employee");
  const categories = await api<{ id: string; name: string }[]>(world, "get", "/categories?per_page=100");
  const { id } = await api<{ id: string }>(world, "post", "/employees", {
    partner_id: partner.id,
    kind: "registered",
    job_title: "Operador",
    admitted_on: `${monthsAgo(2)}-01`,
    salary: 250_000,
    salary_category_id: categories.find((category) => category.name === "Salários")?.id,
    previous_month_paid: false,
  });
  const month = monthsAgo(1);
  await api(world, "put", `/employees/${id}/work-schedules/${month}-01`, { minutes: [480, 480, 480, 480, 480, 0, 0] });
  const days = workdays(month);
  const absent = days.find((day) => day >= `${month}-10`)!;
  const [year, number, day] = absent.split("-");
  const br = `${day}/${number}/${year}`;
  const hours = days.length * 8;

  await open(page, `/funcionarios/${id}/ponto?mes=${month}`);
  await page.getByRole("button", { name: "Mais ações", exact: true }).click();
  await page.getByRole("menuitem", { name: "Registrar ausência" }).click();
  const dialog = page.getByRole("dialog", { name: /^Registrar ausência de / });
  await dialog.getByRole("radio", { name: "Falta", exact: true }).check();
  await dialog.getByRole("textbox", { name: "Primeiro dia" }).fill(br);
  await expect(dialog.getByRole("textbox", { name: "Último dia" })).toHaveValue(br);
  await checkAccessible(page);
  await dialog.getByRole("button", { name: "Registrar", exact: true }).click();
  await expect(dialog).toHaveCount(0);

  const row = page.getByRole("row").filter({ has: page.getByRole("button", { name: `Ações do dia ${br}` }) });
  await expect(row).toContainText("Falta");
  await expect(row).toContainText("8 horas a menos");
  const totals = page.getByRole("region").filter({ hasText: "Não é hora extra" });
  await expect(totals).toContainText(`Previsto ${hours}h00`);
  await expect(totals).toContainText(`${hours} horas a menos`);
  await expect(totals).toContainText("1 falta");
  await picture(page, "r2-05-diferenca-com-falta");

  await page.getByRole("button", { name: /^Fechar o mês de / }).click();
  const closing = page.getByRole("dialog", { name: /^Fechar o mês de / });
  await checkAccessible(page);
  await closing.getByRole("button", { name: "Fechar mês", exact: true }).click();
  await expect(page.getByRole("status").filter({ hasText: "mês fechado" })).toBeVisible();
  await expect(row).toContainText("Falta");
  await expect(totals).toContainText(`${hours} horas a menos`);
  await page.getByRole("button", { name: "Mais ações", exact: true }).click();
  await expect(page.getByRole("menuitem", { name: /^Registrar ausência/ })).toBeDisabled();
});

async function atBothWidths(page: Page, name: string, check: () => Promise<void>): Promise<void> {
  for (const [width, height] of [[1280, 720], [390, 844]] as const) {
    await page.setViewportSize({ width, height });
    await check();
    await checkAccessible(page);
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
    ).toBeLessThanOrEqual(1);
    await picture(page, `${name}-${width}`);
  }
  await page.setViewportSize({ width: 1280, height: 720 });
}

const shown = (page: Page, row: string, text: string) =>
  page.locator("tr, li").filter({ hasText: row }).getByText(text).filter({ visible: true }).first();

test("shows what a paid guide holds of a purchase undone after the payment", async ({ page }) => {
  test.setTimeout(240_000);
  const world = await newWorld(page, "a-mais");
  const government = await withholding(world);
  const line = await producerGrain(world, sacks(200));
  await api(world, "post", "/board-prices", { product_id: line.product_id, price_per_sack: 12_000 });
  const purchase = await bought(world, { ...line, quantity: sacks(200), spot_price: {} });
  const guides = () => titles(world, `kind=payable&partner_id=${government}`);
  await expect.poll(async () => (await guides()).map((row) => row.amount), { timeout: 30_000 }).toEqual([39_120]);
  const [guide] = await guides();
  const till = await api<{ id: string }>(world, "post", "/accounts", {
    name: "Caixa E2E",
    kind: "cash",
    opening_balance: 1_000_000,
    opening_on: dayInBrasilia(-1),
  });
  await api(world, "post", "/settlements", {
    title_id: guide.id,
    installment_number: 1,
    account_id: till.id,
    amount: 39_120,
    settled_on: dayInBrasilia(),
  });
  const { description } = await api<{ description: string }>(world, "get", `/titles/${guide.id}`);

  await undoPurchase(page, world, purchase);

  await expect
    .poll(
      () => api<{ difference_amount: number | null }>(world, "get", `/titles/${guide.id}`),
      { timeout: 30_000 },
    )
    .toMatchObject({ status: "settled", amount: 39_120, difference_amount: 39_120 });

  const month = monthsAgo(0);
  const [year, number] = month.split("-").map(Number);
  const lastDay = new Date(Date.UTC(year, number, 0)).getUTCDate();
  await open(page, `/financeiro/impostos-retidos?periodo=personalizado&de=${month}-01&ate=${month}-${lastDay}`);
  await atBothWidths(page, "guias-01-impostos-retidos", async () => {
    const block = page.getByRole("region", { name: "Guias do período" });
    await expect(block.getByText("R$ 391,20 a mais")).toBeVisible();
    await expect(shown(page, "Produtor E2E", "R$ 391,20 a mais")).toBeVisible();
  });

  await open(page, "/financeiro/contas-a-pagar?situacao=settled");
  await atBothWidths(page, "guias-02-contas-a-pagar", async () => {
    await expect(shown(page, description, "R$ 391,20 a mais")).toBeVisible();
  });

  await open(page, `/financeiro/contas-a-pagar/${guide.id}`);
  await atBothWidths(page, "guias-03-conta-a-mais", async () => {
    await expect(
      page.getByRole("status").filter({ hasText: "desta guia são de compras desfeitas" }),
    ).toContainText("R$ 391,20 desta guia");
    await expect(page.getByText("R$ 391,20 a mais").filter({ visible: true }).first()).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Estornos" })).toHaveCount(0);
  });
});

test("shows the reversal of a canceled sale on its bill, with the reason and who", async ({ page }) => {
  test.setTimeout(240_000);
  const world = await newWorld(page, "estornos");
  const soy = await grain(world);
  const buyer = await newPartner(world, "Compradora E2E", "customer");
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  await api(world, "post", "/movements", { kind: "entry", lines: [{ ...line, quantity: sacks(1000) }] });
  await api(world, "post", "/movements", {
    kind: "exit",
    counterparty_id: buyer.id,
    lines: [{ ...line, quantity: sacks(100) }],
  });
  const sales = () => api<{ id: string }[]>(world, "get", `/sales?buyer_id=${buyer.id}`);
  await expect.poll(async () => (await sales()).length, { timeout: 30_000 }).toBe(1);
  const [{ id: saleId }] = await sales();
  const contract = await api<{ id: string }>(world, "post", "/contracts", {
    kind: "sale",
    partner_id: buyer.id,
    product_id: soy.productId,
    harvest_id: soy.harvestId,
    quantity: sacks(60),
    pricing: "fixed",
    price_per_sack: 13_000,
    payment_modality: "on_delivery",
    delivery_from: dayInBrasilia(-20),
    delivery_until: dayInBrasilia(60),
  });
  const { version } = await api<{ version: number }>(world, "get", `/sales/${saleId}`);
  await api(world, "put", `/sales/${saleId}/allocations`, {
    version,
    allocations: [{ contract_id: contract.id, quantity: sacks(60) }],
  });
  const receivables = () => titles(world, `kind=receivable&partner_id=${buyer.id}`);
  await expect.poll(async () => (await receivables()).map((row) => row.amount), { timeout: 30_000 }).toEqual([780_000]);
  const [bill] = await receivables();

  await open(page, `/comercial/vendas/${saleId}`);
  await page.getByRole("button", { name: "Mais ações" }).click();
  await page.getByRole("menuitem", { name: "Cancelar venda" }).click();
  const dialog = page.getByRole("dialog", { name: "Cancelar esta venda?" });
  await dialog.getByRole("radio", { name: "Doação" }).check();
  await dialog.getByRole("textbox", { name: "Motivo" }).fill("Festa da comunidade");
  await checkAccessible(page);
  await dialog.getByRole("button", { name: "Cancelar venda", exact: true }).click();
  await expect(page.getByText("Venda cancelada.").first()).toBeVisible();
  await expect.poll(async () => (await title(world, bill.id)).status, { timeout: 30_000 }).toBe("reversed");

  await open(page, `/financeiro/contas-a-receber/${bill.id}`);
  await atBothWidths(page, "estornos-01-conta", async () => {
    const reversals = page.getByRole("region", { name: "Estornos" });
    await expect(reversals.getByText("Venda cancelada", { exact: true })).toBeVisible();
    await expect(reversals.getByText("Pessoa de Teste")).toBeVisible();
    await expect(reversals.getByText("R$ 7.800,00")).toBeVisible();
    await expect(page.getByText("Estornada", { exact: true }).filter({ visible: true }).first()).toBeVisible();
    await expect(page.getByText("Nenhuma baixa nesta conta.")).toBeVisible();
    await expect(page.getByRole("button", { name: /^(Estornar|Corrigir|Dar baixa)/ })).toHaveCount(0);
  });

  await open(page, "/financeiro/contas-a-receber?situacao=reversed");
  await atBothWidths(page, "estornos-02-contas-a-receber", async () => {
    await expect(shown(page, "Compradora E2E", "Estornado R$ 7.800,00")).toBeVisible();
  });
});
