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
test.describe.configure({ timeout: 90_000 });

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";

type Account = { id: string; balance: number };
type Purchase = { stock_movement_id: string | null; withheld_value: number | null; net_value: number | null };
type Ticket = { stock_status: string; scale_code: string; manual?: { approval?: { status: string; version: number } | null } | null };

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

const headers = (world: World) => ({ Origin: ORIGIN, "X-Company-Id": world.companyId });

async function cashAccount(world: World, opening_balance: number, opening_on: string): Promise<string> {
  const { id } = await api<Account>(world, "post", "/accounts", {
    name: "Caixa E2E",
    kind: "cash",
    opening_balance,
    opening_on,
  });
  return id;
}

async function pricedSale(world: World, buyerId: string, line: Record<string, string>) {
  await api(world, "post", "/movements", {
    kind: "exit",
    counterparty_id: buyerId,
    lines: [{ ...line, quantity: sacks(100) }],
  });
  const sales = () => api<{ id: string; version: number }[]>(world, "get", `/sales?buyer_id=${buyerId}`);
  await expect.poll(async () => (await sales()).length, { timeout: 30_000 }).toBe(1);
  const [sale] = await sales();
  await api(world, "patch", `/sales/${sale.id}`, { version: sale.version, buyer_id: buyerId, price_per_sack: 13_000 });
  const titles = () => api<{ id: string }[]>(world, "get", `/titles?kind=receivable&partner_id=${buyerId}`);
  await expect.poll(async () => (await titles()).length, { timeout: 30_000 }).toBe(1);
  return (await titles())[0].id;
}

async function receivedSale(world: World) {
  const soy = await grain(world);
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  const buyer = await newPartner(world, "Compradora E2E", "customer");
  await api(world, "post", "/movements", { kind: "entry", lines: [{ ...line, quantity: sacks(1000) }] });
  const account = await cashAccount(world, 0, dayInBrasilia(-1));
  const titleId = await pricedSale(world, buyer.id, line);
  await api(world, "post", "/settlements", {
    title_id: titleId,
    installment_number: 1,
    account_id: account,
    amount: 1_300_000,
    settled_on: dayInBrasilia(),
  });
  return { buyer, account, titleId };
}

async function reverseReceipt(page: Page, titleId: string, choice: string): Promise<void> {
  await open(page, `/financeiro/contas-a-receber/${titleId}`);
  await page.getByRole("button", { name: /^Estornar a baixa de / }).first().click();
  const dialog = page.getByRole("alertdialog", { name: /^Estornar a baixa de / });
  await expect(dialog.getByRole("radio", { name: "Devolver o dinheiro" })).toBeChecked();
  await dialog.getByRole("radio", { name: choice }).check();
  await dialog.getByRole("textbox", { name: "Motivo do estorno" }).fill("Cliente desistiu da compra");
  await checkAccessible(page);
  await dialog.getByRole("button", { name: "Estornar baixa", exact: true }).click();
  await expect(dialog).toHaveCount(0);
}

const balanceOf = async (world: World, id: string) => (await api<Account>(world, "get", `/accounts/${id}`)).balance;
const openAmount = async (world: World, id: string) =>
  (await api<{ open_amount: number }>(world, "get", `/titles/${id}`)).open_amount;
const credits = async (world: World) =>
  (await api<{ customer_credits: number }>(world, "get", "/finance/reports/receiving-capacity")).customer_credits;

test("keeps a reversed receipt as the customer's credit and uses it on another receivable", async ({ page }) => {
  const world = await newWorld(page, "credito");
  const { buyer, account, titleId } = await receivedSale(world);
  const categories = await api<{ id: string; name: string }[]>(world, "get", "/categories?per_page=100");
  const other = await api<{ id: string }>(world, "post", "/titles", {
    kind: "receivable",
    description: "Outra conta E2E",
    partner_id: buyer.id,
    category_id: categories.find((each) => each.name === "Outras receitas")?.id,
    installments: [{ due_on: dayInBrasilia(10), amount: 500_000 }],
  });
  expect(await credits(world)).toBe(0);

  await reverseReceipt(page, titleId, "Deixar como crédito do cliente");
  await expect.poll(() => credits(world)).toBe(1_300_000);
  expect(await balanceOf(world, account)).toBe(1_300_000);
  expect(await openAmount(world, titleId)).toBe(1_300_000);

  await open(page, `/financeiro/contas-a-receber/${other.id}`);
  await page.getByRole("button", { name: /^Usar nesta conta o / }).click();
  const use = page.getByRole("dialog", { name: "Usar o crédito do cliente nesta conta" });
  await checkAccessible(page);
  await use.getByRole("button", { name: "Usar crédito", exact: true }).click();
  await expect(use).toHaveCount(0);

  await expect.poll(() => openAmount(world, other.id)).toBe(0);
  expect(await credits(world)).toBe(800_000);
  expect(await balanceOf(world, account)).toBe(1_300_000);
  await picture(page, "g7-01-credito-usado");
});

test("gives the money back when a receipt is reversed with that answer", async ({ page }) => {
  const world = await newWorld(page, "devolve");
  const { account, titleId } = await receivedSale(world);
  expect(await balanceOf(world, account)).toBe(1_300_000);

  await reverseReceipt(page, titleId, "Devolver o dinheiro");

  await expect.poll(() => balanceOf(world, account)).toBe(0);
  expect(await openAmount(world, titleId)).toBe(1_300_000);
  expect(await credits(world)).toBe(0);
});

async function approvedTicket(world: World, data: Record<string, unknown>): Promise<string> {
  const { id } = await api<{ id: string }>(world, "post", "/manual-tickets", {
    tare_weight_kg: 10_000,
    second_weighing_at: new Date(Date.now() - 60_000).toISOString(),
    ...data,
  });
  const ticket = () => api<Ticket>(world, "get", `/tickets/${id}`);
  const { manual } = await ticket();
  if (manual?.approval?.status === "waiting") {
    await api(world, "post", `/manual-tickets/${id}/approve`, { version: manual.approval.version }, 200);
  }
  await expect.poll(async () => (await ticket()).stock_status, { timeout: 30_000 }).toBe("posted");
  return (await ticket()).scale_code;
}

test("shows the farm its own grain leaving the merchant, without buyer, price or plate", async ({ page }) => {
  const merchant = await newWorld(page, "saidas");
  const soy = await grain(merchant);
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  const document = randomCpf();
  const company = await api<{ id: string }>(merchant, "post", "/companies", {
    name: "Fazenda E2E Vinculada",
    document,
    kind: "farm",
  });
  const partner = await api<{ id: string }>(merchant, "post", "/partners", {
    name: "Fazenda no cadastro E2E",
    document,
    phone: `+55${randomMobile()}`,
    types: ["producer"],
  });
  await api(merchant, "post", "/company-links", { farm_company_id: company.id, partner_id: partner.id });
  await api(merchant, "post", "/movements", {
    kind: "entry",
    lines: [{ ...line, owner_id: partner.id, quantity: sacks(1000) }],
  });
  const buyer = await newPartner(merchant, "Compradora E2E", "customer");
  await approvedTicket(merchant, {
    direction: "outbound",
    product_id: soy.productId,
    own_stock: true,
    partners: { customer: buyer.id },
    gross_weight_kg: 25_000,
    tractor_plate: "DEF4G56",
  });
  const code = await approvedTicket(merchant, {
    direction: "outbound",
    product_id: soy.productId,
    partners: { producer: partner.id },
    gross_weight_kg: 30_000,
    tractor_plate: "ABC1D23",
  });
  const undone = await api<{ id: string }>(merchant, "post", "/movements", {
    kind: "exit",
    reason: "Teste de navegador",
    lines: [{ ...line, owner_id: partner.id, quantity: sacks(100) }],
  });
  await api(merchant, "post", `/movements/${undone.id}/reverse`, { reason: "Teste de navegador" }, 200);
  await page.addInitScript((id) => {
    window.localStorage.setItem("active_company_id", id);
    window.sessionStorage.setItem("active_company_id", id);
  }, company.id);

  await open(page, "/estoque/saidas-na-cerealista");
  const exits = page.getByRole("region", { name: "Cerealista E2E Publicação" });
  await expect(exits).toContainText(`Ticket ${code}`);
  await expect(exits).toContainText("Desfeita");
  await expect(exits).toContainText(/Total do período: Soja E2E\s*20\.000\s*kg/);
  const main = page.getByRole("main");
  await expect(main).not.toContainText("Compradora E2E");
  await expect(main).not.toContainText("R$");
  await expect(main).not.toContainText(/ABC1D23|DEF4G56/);
  await checkAccessible(page);
  await picture(page, "g7-02-saidas-na-cerealista");
});

function note(issuer: string, recipient: string) {
  const day = dayInBrasilia(-1);
  const number = 4821;
  const serial = String(number).padStart(9, "0");
  const body = `41${day.slice(2, 4)}${day.slice(5, 7)}${issuer.padStart(14, "0")}55001${serial}1${serial.slice(1)}`;
  const sum = [...body].reverse().reduce((total, digit, index) => total + Number(digit) * ((index % 8) + 2), 0);
  const key = `${body}${11 - (sum % 11) >= 10 ? 0 : 11 - (sum % 11)}`;
  const tag = recipient.length === 11 ? "CPF" : "CNPJ";
  const xml = `<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><NFe><infNFe Id="NFe${key}" versao="4.00">
<ide><cUF>41</cUF><mod>55</mod><serie>1</serie><nNF>${number}</nNF><dhEmi>${day}T10:30:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb></ide>
<emit><CPF>${issuer}</CPF><xNome>Produtor E2E</xNome><enderEmit><xLgr>Rua A</xLgr><nro>10</nro><xBairro>Centro</xBairro><cMun>4106902</cMun><xMun>Curitiba</xMun><UF>PR</UF><CEP>80000000</CEP></enderEmit><IE>9087654321</IE></emit>
<dest><${tag}>${recipient}</${tag}><xNome>Cerealista Exemplo</xNome></dest>
<total><ICMSTot><vNF>24000.00</vNF></ICMSTot></total>
</infNFe></NFe></nfeProc>`;
  return { name: "nota-4821.xml", mimeType: "text/xml", buffer: Buffer.from(xml) };
}

async function taxedPurchase(world: World, producer_note: "with_note" | "without_note") {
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
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  const document = randomCpf();
  const producer = await api<{ id: string }>(world, "post", "/partners", {
    name: "Produtor E2E",
    document,
    phone: `+55${randomMobile()}`,
    types: ["producer"],
  });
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
    producer_note,
    spot_price: {},
  });
  const read = () => api<Purchase>(world, "get", `/purchases/${id}`);
  await expect.poll(async () => (await read()).stock_movement_id, { timeout: 30_000 }).not.toBeNull();
  const attachNote = async () => {
    const companies = await api<{ id: string; document: string }[]>(world, "get", "/companies");
    const own = companies.find((company) => company.id === world.companyId)?.document.replace(/\D/g, "") ?? "";
    const response = await world.request.post(`${API_URL}/invoices`, {
      headers: headers(world),
      multipart: { operation: "purchase", operation_id: id, xml: note(document, own) },
    });
    expect(response.status(), await response.text()).toBe(201);
  };
  return { id, read, attachNote };
}

test("lists a purchase waiting for its note until the note is attached", async ({ page }) => {
  const world = await newWorld(page, "espera");
  const { attachNote } = await taxedPurchase(world, "with_note");

  await open(page, "/financeiro/impostos-retidos");
  const waiting = page.getByRole("table", { name: /^Compras à espera de nota da guia / });
  await expect(waiting).toContainText("Produtor E2E");
  await expect(waiting).toContainText("391,20");
  await expect(waiting.getByRole("link", { name: /Anexar nota/ })).toBeVisible();
  await checkAccessible(page);
  await picture(page, "g7-03-compra-a-espera");

  await attachNote();

  await open(page, "/financeiro/impostos-retidos");
  await expect(page.getByRole("table", { name: "Totais do período por imposto" })).toContainText("391,20");
  await expect(waiting).toHaveCount(0);
  await expect
    .poll(async () => JSON.stringify(await api(world, "get", "/purchase-withholdings/waiting-for-note")))
    .not.toContain("Produtor E2E");
});

test("withholds the tax when the note of a purchase answered without one arrives", async ({ page }) => {
  const world = await newWorld(page, "chegou");
  const { id, read, attachNote } = await taxedPurchase(world, "without_note");
  expect((await read()).withheld_value ?? 0).toBe(0);
  await attachNote();

  await open(page, `/comercial/compras/${id}`);
  await page.getByRole("link", { name: "Reter o imposto" }).click();
  await expect(page.getByRole("radio", { name: "Sim, tem nota" })).toBeChecked();
  await checkAccessible(page);
  await page.getByRole("button", { name: "Salvar", exact: true }).click();

  await expect.poll(async () => (await read()).withheld_value, { timeout: 30_000 }).toBe(39_120);
  expect((await read()).net_value).toBe(2_360_880);
});

test("refuses a payment to an employee in a closed month and saves it in the current one", async ({ page }) => {
  const world = await newWorld(page, "fechado");
  const last = monthsAgo(1);
  const now = monthsAgo(0);
  const written = (month: string) => `${month.slice(5)}/${month.slice(0, 4)}`;
  const account = await cashAccount(world, 1_000_000, `${last}-01`);
  await api(world, "patch", `/accounts/${account}/close-settings`, { first_close_month: last, version: 0 });
  const employee = await newPartner(world, "Ajudante Inventado", "employee");
  const categories = await api<{ id: string; name: string }[]>(world, "get", "/categories?per_page=100");
  await api(world, "post", "/employees", {
    partner_id: employee.id,
    kind: "registered",
    job_title: "Operador",
    admitted_on: `${monthsAgo(2)}-01`,
    salary: 300_000,
    salary_category_id: categories.find((each) => each.name === "Salários")?.id,
    previous_month_paid: false,
  });
  const closed = await world.request.post(`${API_URL}/accounts/${account}/period-closes`, {
    headers: headers(world),
    data: { month: last, counted_balance_cents: 1_000_000 },
  });
  expect(closed.ok(), await closed.text()).toBe(true);
  const bonuses = async () =>
    (await api<{ kind: string; reference_month: string }[]>(world, "get", "/employee-payments?per_page=100")).filter(
      (payment) => payment.kind === "bonus",
    );

  await open(page, "/financeiro/pagamentos-a-funcionarios/novo");
  await page.getByRole("combobox", { name: "Funcionário" }).click();
  await page.getByRole("option", { name: /Ajudante Inventado/ }).click();
  await page.getByRole("combobox", { name: "Tipo" }).click();
  await page.getByRole("option", { name: "Prêmio" }).click();
  await page.getByRole("textbox", { name: /^Mês de referência/ }).fill(written(last).replace("/", ""));
  await page.getByRole("textbox", { name: "Valor" }).fill("500,00");
  await page.getByRole("button", { name: "Continuar", exact: true }).click();
  await page.getByRole("button", { name: /^Registrar pagamento/ }).click();

  const move = page.getByRole("button", { name: `Lançar em ${written(now)}` });
  await expect(move).toBeVisible();
  expect(await bonuses()).toEqual([]);
  await checkAccessible(page);
  await picture(page, "g7-04-mes-fechado");
  await move.click();
  await expect(page.getByRole("textbox", { name: /^Observações/ })).toHaveValue(
    `Referente a ${written(last)}, lançado depois do fechamento.`,
  );
  await page.getByRole("button", { name: /^Registrar pagamento/ }).click();

  await expect.poll(async () => (await bonuses()).map((payment) => payment.reference_month.slice(0, 7))).toEqual([now]);
});

test("keeps the weight of a seed's package after reload", async ({ page }) => {
  const world = await newWorld(page, "embalagem");
  await open(page, "/estoque/produtos/novo");
  await page.getByRole("combobox", { name: "Categoria" }).click();
  await page.getByRole("option", { name: "Sementes", exact: true }).click();
  await page.getByRole("combobox", { name: "Cultura" }).click();
  await page.getByRole("option", { name: "Soja", exact: true }).click();
  const kilogram = page.getByRole("radio", { name: "Quilograma (kg)" });
  if (await kilogram.isVisible()) await kilogram.check();
  await page.getByRole("textbox", { name: /^Quilos por embalagem/ }).fill("20,5");
  await page.getByRole("textbox", { name: "Nome" }).fill("Semente E2E");
  await checkAccessible(page);
  await page.getByRole("button", { name: "Cadastrar produto", exact: true }).click();

  const products = () => api<{ id: string; package_grams: number | null }[]>(world, "get", "/products?per_page=100");
  await expect.poll(async () => (await products()).map((product) => product.package_grams)).toEqual([20_500]);
  const [{ id }] = await products();
  await open(page, `/estoque/produtos/${id}`);
  await expect(page.getByRole("textbox", { name: /^Quilos por embalagem/ })).toHaveValue("20,5");
  await page.reload();
  await expect(page.getByRole("textbox", { name: /^Quilos por embalagem/ })).toHaveValue("20,5");
  await picture(page, "g7-05-peso-da-embalagem");
});
