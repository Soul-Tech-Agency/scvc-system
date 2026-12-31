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
  newMember,
  newPartner,
  newWorld,
  picture,
  sacks,
  type World,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";
const headers = (world: World) => ({ Origin: ORIGIN, "X-Company-Id": world.companyId });
const br = (day: string) => day.split("-").reverse().join("/");

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function approvedTicket(world: World, data: Record<string, unknown>) {
  const { id } = await api<{ id: string }>(world, "post", "/manual-tickets", {
    tare_weight_kg: 10_000,
    second_weighing_at: new Date(Date.now() - 60_000).toISOString(),
    ...data,
  });
  const ticket = () =>
    api<{ stock_status: string; manual?: { approval?: { status: string; version: number } | null } | null }>(
      world,
      "get",
      `/tickets/${id}`,
    );
  const { manual } = await ticket();
  if (manual?.approval?.status === "waiting") {
    await api(world, "post", `/manual-tickets/${id}/approve`, { version: manual.approval.version }, 200);
  }
  await expect.poll(async () => (await ticket()).stock_status, { timeout: 30_000 }).toBe("posted");
  return id;
}

async function followNotice(page: Page, title: string): Promise<void> {
  await page.reload();
  await waitForHydration(page);
  await page.getByRole("banner").getByRole("button", { name: /^Avisos/ }).click();
  const notices = page.getByRole("dialog", { name: "Avisos" });
  const card = notices.getByRole("link", { name: new RegExp(title) });
  await expect(card).toBeVisible();
  await checkAccessible(page);
  await card.click();
  await expect(page).toHaveURL(/\/comercial\/compras\/pedidos\?situacao=/);
}

test("tells the approver and then the buyer in the bell, and each card opens the filtered list", async ({
  page,
  browser,
}) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "avisocompra");
  await api(world, "patch", "/procurement/settings", { approval_required: true });
  const { id } = await api<{ id: string }>(world, "post", "/purchase-requests", {
    item: "Cimento E2E",
    quantity: "10",
    unit: "bag",
    requested_by: "José",
  });
  await api(world, "post", `/purchase-requests/${id}/quotes`, {
    store_name: "Loja Inventada",
    product_unit_price: 38_000,
    service_unit_price: 0,
  });
  const member = await newMember(browser, world, ["purchase_request:read", "quote:read", "quote:update"]);

  await open(member.page, `/comercial/compras/pedidos/${id}`);
  await member.page.getByRole("button", { name: "Escolher Loja Inventada", exact: true }).click();
  const choice = member.page.getByRole("dialog", { name: "Escolher Loja Inventada?" });
  await choice.getByRole("button", { name: "Escolher loja", exact: true }).click();
  await expect(member.page.getByText("Loja escolhida.").first()).toBeVisible();

  await open(page, "/inicio");
  await followNotice(page, "Pedido espera aprovação");
  await expect(page).toHaveURL(/situacao=awaiting_approval/);
  await page.getByRole("link", { name: /^Pedido \d/ }).first().click();
  await page.getByRole("button", { name: "Aprovar", exact: true }).click();
  const approval = page.getByRole("dialog", { name: "Aprovar a compra na Loja Inventada?" });
  await approval.getByRole("button", { name: "Aprovar", exact: true }).click();
  await expect(page.getByText("Compra aprovada.").first()).toBeVisible();

  await followNotice(member.page, "Pedido aprovado, já pode comprar");
  await expect(member.page).toHaveURL(/situacao=approved/);
  await expect(member.page.getByRole("link", { name: /^Pedido \d/ }).first()).toBeVisible();
  await member.page.context().close();
});

test("hides the salary another company's account paid from who doesn't see the payroll", async ({ page, browser }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "salariofora");
  const other = await api<{ id: string }>(world, "post", "/companies", {
    name: "Fazenda Exemplo",
    document: randomCpf(),
    kind: "grain_merchant",
  });
  const employer: World = { ...world, companyId: other.id };
  const account = await api<{ id: string }>(world, "post", "/accounts", {
    name: "Caixa E2E",
    kind: "cash",
    opening_balance: 1_000_000,
    opening_on: `${monthsAgo(2)}-01`,
  });
  const link = await api<{ id: string }>(world, "post", "/sharing-links", { company_id: other.id });
  await api(world, "post", `/sharing-links/${link.id}/offers`, { account_id: account.id });

  let categoryId: string | undefined;
  await expect
    .poll(
      async () => {
        const categories = await api<{ id: string; name: string }[]>(employer, "get", "/categories?per_page=100");
        categoryId = categories.find((category) => category.name === "Salários")?.id;
        return categoryId;
      },
      { timeout: 30_000 },
    )
    .toBeDefined();
  const employee = await newPartner(employer, "Ajudante Inventado", "employee");
  await api(employer, "post", "/employees", {
    partner_id: employee.id,
    kind: "registered",
    job_title: "Operador",
    admitted_on: `${monthsAgo(2)}-01`,
    salary: 300_000,
    salary_category_id: categoryId,
    previous_month_paid: false,
  });
  const month = monthsAgo(1);
  const salaries = () =>
    api<{ title_id: string }[]>(
      employer,
      "get",
      `/employee-payments?employee_id=${employee.id}&kind=salary&from_month=${month}&to_month=${month}&per_page=100`,
    );
  await expect.poll(async () => (await salaries()).length, { timeout: 30_000 }).toBe(1);
  const [{ title_id }] = await salaries();
  await api(employer, "post", "/intercompany-payments", {
    title_id,
    installment_number: 1,
    account_id: account.id,
    amount: 300_000,
    settled_on: dayInBrasilia(),
  });

  const receivables = (reader: World, query = "") =>
    api<{ id: string; description: string }[]>(reader, "get", `/titles?kind=receivable${query}&per_page=100`);
  const [bill] = await receivables(world);
  const original = bill!.description;
  expect(original).not.toContain("Pagamento de pessoal");

  const member = await newMember(browser, world, ["title:read", "transaction:read", "account:read"]);
  for (const path of [`/financeiro/contas-a-receber/${bill!.id}`, "/financeiro/lancamentos"]) {
    await open(member.page, path);
    const main = member.page.getByRole("main");
    await expect(main.getByText("Pagamento de pessoal").first()).toBeVisible();
    await expect(main.getByText(original)).toHaveCount(0);
    await checkAccessible(member.page);
  }
  await picture(member.page, "g13-01-salario-outra-empresa");
  const asMember: World = { ...world, request: member.page.context().request };
  const search = `&q=${encodeURIComponent(original.slice(0, 40))}`;
  expect(await receivables(world, search)).toHaveLength(1);
  expect(await receivables(asMember, search)).toEqual([]);
  expect((await receivables(asMember, "&q=pessoal")).map((row) => row.description)).toEqual(["Pagamento de pessoal"]);
  await member.page.context().close();

  await open(page, "/financeiro/lancamentos");
  await expect(page.getByRole("main").getByText(original).first()).toBeVisible();
});

test("names both harvests of an exit the stock split, with the kilos of each", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "duassafras");
  const soy = await grain(world);
  const older = await api<{ id: string }>(world, "post", "/harvests", {
    name: "Safra Antiga E2E",
    crop: "soybean",
    starts_on: dayInBrasilia(-500),
    ends_on: dayInBrasilia(-201),
  });
  for (const [harvest_id, quantity] of [
    [older.id, sacks(100)],
    [soy.harvestId, sacks(1000)],
  ] as const) {
    await api(world, "post", "/movements", {
      kind: "entry",
      lines: [{ product_id: soy.productId, harvest_id, quantity }],
    });
  }
  const buyer = await newPartner(world, "Compradora E2E", "customer");
  const id = await approvedTicket(world, {
    direction: "outbound",
    product_id: soy.productId,
    own_stock: true,
    partners: { customer: buyer.id },
    gross_weight_kg: 30_000,
    tractor_plate: "ABC1D23",
  });

  await open(page, `/balanca/tickets/${id}`);
  await expect(page.getByText("O estoque dividiu a saída assim:")).toBeVisible();
  const part = (name: string) => page.getByRole("listitem").filter({ hasText: `${name}:` });
  await expect(part("Safra Antiga E2E")).toContainText(/\b6\.000\skg/);
  await expect(part("Safra E2E")).toContainText(/14\.000\skg/);
  await checkAccessible(page);
  await picture(page, "g13-02-saida-em-duas-safras");
});

function note(issuer: string, recipient: string) {
  const day = dayInBrasilia();
  const number = 4821;
  const serial = String(number).padStart(9, "0");
  const body = `41${day.slice(2, 4)}${day.slice(5, 7)}${issuer.padStart(14, "0")}55001${serial}1${serial.slice(1)}`;
  const sum = [...body].reverse().reduce((total, digit, index) => total + Number(digit) * ((index % 8) + 2), 0);
  const key = `${body}${11 - (sum % 11) >= 10 ? 0 : 11 - (sum % 11)}`;
  const tag = (document: string) => (document.length === 11 ? "CPF" : "CNPJ");
  const xml = `<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><NFe><infNFe Id="NFe${key}" versao="4.00">
<ide><cUF>41</cUF><mod>55</mod><serie>1</serie><nNF>${number}</nNF><dhEmi>${day}T00:00:01-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb></ide>
<emit><${tag(issuer)}>${issuer}</${tag(issuer)}><xNome>Cerealista Exemplo</xNome><enderEmit><xLgr>Rua A</xLgr><nro>10</nro><xBairro>Centro</xBairro><cMun>4106902</cMun><xMun>Curitiba</xMun><UF>PR</UF><CEP>80000000</CEP></enderEmit><IE>9087654321</IE></emit>
<dest><${tag(recipient)}>${recipient}</${tag(recipient)}><xNome>Compradora E2E</xNome></dest>
<total><ICMSTot><vNF>40000.00</vNF></ICMSTot></total>
</infNFe></NFe></nfeProc>`;
  return { name: "nota-4821.xml", mimeType: "text/xml", buffer: Buffer.from(xml) };
}

test("ties a note issued outside to a sale and asks before issuing a second one", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "notavenda");
  const soy = await grain(world);
  await api(world, "post", "/movements", {
    kind: "entry",
    lines: [{ product_id: soy.productId, harvest_id: soy.harvestId, quantity: sacks(1000) }],
  });
  const document = randomCpf();
  const buyer = await api<{ id: string }>(world, "post", "/partners", {
    name: "Compradora E2E",
    document,
    phone: `+55${randomMobile()}`,
    types: ["customer"],
  });
  await approvedTicket(world, {
    direction: "outbound",
    product_id: soy.productId,
    own_stock: true,
    partners: { customer: buyer.id },
    gross_weight_kg: 30_000,
    tractor_plate: "ABC1D23",
  });
  const sales = () => api<{ id: string }[]>(world, "get", "/sales?per_page=100");
  await expect.poll(async () => (await sales()).length, { timeout: 30_000 }).toBe(1);
  const [sale] = await sales();
  await api(world, "patch", `/sales/${sale!.id}`, { price_per_sack: 12_000 });
  const companies = await api<{ id: string; document: string }[]>(world, "get", "/companies");
  const own = companies.find((company) => company.id === world.companyId)?.document.replace(/\D/g, "") ?? "";

  await open(page, `/comercial/vendas/${sale!.id}`);
  await page.getByRole("link", { name: "Anexar nota", exact: true }).click();
  await page.getByLabel("XML da nota (opcional)").setInputFiles(note(own, document));
  await page.getByRole("button", { name: "Continuar" }).click();
  await page.getByRole("button", { name: "Anexar nota" }).click();
  await expect(page.getByText("Nota anexada.").first()).toBeVisible({ timeout: 30_000 });

  await open(page, `/comercial/vendas/${sale!.id}`);
  const row = page.getByRole("row").filter({ has: page.getByRole("link", { name: "4821", exact: true }) });
  await expect(row).toContainText("Emitida fora do sistema");
  await page.getByRole("button", { name: "Emitir nota fiscal" }).click();
  const question = page.getByRole("alertdialog", { name: "Emitir outra nota para esta venda?" });
  await expect(question).toContainText("Esta venda já tem a nota 4821, emitida fora do sistema");
  await checkAccessible(page);
  await picture(page, "g13-03-segunda-nota");
  await question.getByRole("button", { name: "Voltar" }).click();
  await expect(question).toHaveCount(0);
  expect(await api<unknown[]>(world, "get", `/invoices?operation=sale&operation_id=${sale!.id}`)).toHaveLength(1);
});

test("refuses a due date in a closed month and offers the default date again", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "vencefechado");
  const soy = await grain(world);
  const last = monthsAgo(1);
  const bought = `${monthsAgo(2)}-15`;
  const account = await api<{ id: string; close_settings_version: number }>(world, "post", "/accounts", {
    name: "Caixa E2E",
    kind: "cash",
    opening_balance: 100_000,
    opening_on: `${last}-01`,
  });
  await api(world, "patch", `/accounts/${account.id}/close-settings`, {
    first_close_month: last,
    version: account.close_settings_version,
  });
  const closed = await world.request.post(`${API_URL}/accounts/${account.id}/period-closes`, {
    headers: headers(world),
    data: { month: last, counted_balance_cents: 100_000 },
  });
  expect(closed.ok(), await closed.text()).toBe(true);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  await api(world, "post", "/movements", {
    kind: "entry",
    occurred_at: `${monthsAgo(2)}-01T12:00:00Z`,
    lines: [{ product_id: soy.productId, harvest_id: soy.harvestId, owner_id: producer.id, quantity: sacks(200) }],
  });
  await api(world, "post", "/board-prices", {
    product_id: soy.productId,
    price_per_sack: 12_000,
    effective_at: `${bought}T09:00:00-03:00`,
  });
  const purchases = () => api<unknown[]>(world, "get", "/purchases");

  await open(
    page,
    `/comercial/compras/nova?produtor=${producer.id}&produto=${soy.productId}&safra=${soy.harvestId}`,
  );
  await page.getByRole("textbox", { name: "Data da compra" }).fill(br(bought));
  await page.getByRole("textbox", { name: "Hora da compra" }).fill("10:00");
  await page.getByRole("textbox", { name: "Quantidade", exact: true }).fill("100");
  await page.getByRole("radio", { name: "Pela lousa do dia" }).check();
  await page.getByRole("radio", { name: "Sim, a nota já está aqui" }).check();
  const due = page.getByRole("textbox", { name: "Vencimento", exact: true });
  await expect(due).toHaveValue(br(bought));
  await due.fill(br(`${last}-15`));
  const submit = page.getByRole("button", { name: "Registrar compra", exact: true });
  await submit.click();
  await expect(page.getByText(/O mês .+ está fechado no financeiro\./).first()).toBeVisible();
  await expect(due).toHaveValue(br(`${last}-15`));
  expect(await purchases()).toEqual([]);
  await checkAccessible(page);
  await picture(page, "g13-04-vencimento-em-mes-fechado");

  await page.getByRole("radio", { name: "Parcelar" }).check();
  await page.getByRole("radio", { name: "Uma conta, no vencimento" }).check();
  await page.getByRole("button", { name: "Usar o padrão" }).click();
  await expect(due).toHaveValue(br(bought));
  await submit.click();
  await expect(page).toHaveURL(/\/comercial\/compras\/[0-9a-f-]{36}$/);
  expect(await purchases()).toHaveLength(1);
});

test("says the day's limit of companies on the form and keeps what was typed", async ({ page }) => {
  const world = await newWorld(page, "limitecompanhias");
  for (let count = 2; count <= 5; count += 1) {
    await api(world, "post", "/companies", {
      name: `Cerealista Exemplo ${count}`,
      document: randomCpf(),
      kind: "grain_merchant",
    });
  }

  await open(page, "/companhias/nova");
  const name = page.getByRole("textbox", { name: "Nome da companhia" });
  await name.fill("Cerealista Exemplo 6");
  await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill(randomCpf());
  await page.getByRole("radio", { name: /^Cerealista/ }).check();
  await page.getByRole("button", { name: "Criar companhia" }).click();
  const refusal = page
    .getByRole("alert")
    .filter({ hasText: "Cada pessoa cria no máximo 5 companhias em 24 horas. Tente de novo mais tarde." });
  await expect(refusal).toBeFocused();
  await expect(name).toHaveValue("Cerealista Exemplo 6");
  await checkAccessible(page);
  await picture(page, "g13-05-limite-de-companhias");
});

async function customerWorld(page: Page, label: string) {
  const world = await newWorld(page, label);
  const soy = await grain(world);
  const buyer = await newPartner(world, "Compradora E2E", "customer");
  await api(world, "post", "/movements", {
    kind: "entry",
    lines: [{ product_id: soy.productId, harvest_id: soy.harvestId, quantity: sacks(1000) }],
  });
  const exit = () =>
    approvedTicket(world, {
      direction: "outbound",
      product_id: soy.productId,
      own_stock: true,
      partners: { customer: buyer.id },
      gross_weight_kg: 30_000,
      tractor_plate: "ABC1D23",
    });
  return { world, soy, buyer, exit };
}

async function onlySale(world: World) {
  const sales = () => api<{ id: string }[]>(world, "get", "/sales?per_page=100");
  await expect.poll(async () => (await sales()).length, { timeout: 30_000 }).toBe(1);
  return (await sales())[0]!.id;
}

test("removes a contract typed by mistake, brings it back, and lists what holds one with a load", async ({ page }) => {
  test.setTimeout(180_000);
  const { world, soy, buyer, exit } = await customerWorld(page, "contratoengano");
  const contractOf = (number: string) =>
    api<{ id: string }>(world, "post", "/contracts", {
      kind: "sale",
      number,
      partner_id: buyer.id,
      product_id: soy.productId,
      harvest_id: soy.harvestId,
      quantity: sacks(500),
      delivery_from: dayInBrasilia(-10),
      delivery_until: dayInBrasilia(60),
      pricing: "fixed",
      price_per_sack: 12_000,
      payment_modality: "on_delivery",
    });
  const { id } = await contractOf("902/2026");
  const read = () =>
    api<{ number: string; status: string; removed_by_name?: string | null; delivered: number }>(
      world,
      "get",
      `/contracts/${id}`,
    );
  const copies = async () =>
    (await api<{ attachments: { removed_at: string | null }[] }>(world, "get", `/contracts/${id}`)).attachments.filter(
      (each) => each.removed_at === null,
    );
  const copy = page.getByRole("button", { name: /^Abrir .*contrato/ });
  const openCopy = async () => {
    const answered = page.waitForResponse(
      (response) => response.request().method() === "GET" && /\/attachments\/[^/]+$/.test(new URL(response.url()).pathname),
    );
    await copy.click();
    expect((await answered).status()).toBe(200);
  };

  await open(page, `/comercial/contratos/${id}`);
  await page.getByRole("button", { name: "Adicionar vias" }).first().click();
  const sheet = page.getByRole("dialog", { name: "Adicionar vias assinadas" });
  await sheet
    .locator("input[type=file]")
    .last()
    .setInputFiles({ name: "contrato.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.4\n%%EOF\n") });
  await sheet.getByRole("button", { name: "Enviar", exact: true }).click();
  await expect.poll(async () => (await copies()).length).toBe(1);

  await open(page, `/comercial/contratos/${id}`);
  await page.getByRole("button", { name: "Mais ações" }).click();
  await page.getByRole("menuitem", { name: "Remover" }).click();
  const removal = page.getByRole("alertdialog", { name: /^Remover o contrato de venda 902\/2026/ });
  await removal.getByRole("textbox", { name: "Motivo" }).fill("Digitado duas vezes.");
  await checkAccessible(page);
  await removal.getByRole("button", { name: "Remover", exact: true }).click();
  await expect(page.getByText("Contrato removido.").first()).toBeVisible();
  const by = (await read()).removed_by_name!;
  const when = br(dayInBrasilia());

  await open(page, "/comercial/contratos?situacao=removidos");
  const row = page.getByRole("row").filter({ hasText: "Digitado duas vezes." });
  await expect(row).toContainText(by);
  await expect(row).toContainText(when);
  await checkAccessible(page);
  await row.getByRole("link", { name: /902\/2026/ }).click();
  await expect(page.getByText(`Contrato removido por ${by} em ${when}.`)).toBeVisible();
  await expect(page.getByText("Motivo: Digitado duas vezes.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Adicionar vias" })).toHaveCount(0);
  await openCopy();
  await checkAccessible(page);
  await picture(page, "g14-01-contrato-removido");

  await page.getByRole("button", { name: "Trazer de volta" }).click();
  const restore = page.getByRole("alertdialog", { name: /^Trazer de volta o contrato de venda 902\/2026/ });
  await restore.getByRole("button", { name: "Trazer de volta" }).click();
  await expect(page.getByText("Contrato de volta.").first()).toBeVisible();
  await expect(page.getByText(/^Contrato removido por /)).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Adicionar vias" }).first()).toBeVisible();
  await openCopy();
  expect(await read()).toMatchObject({ number: "902/2026", status: "open" });
  expect(await copies()).toHaveLength(1);

  const loaded = await contractOf("903/2026");
  await exit();
  await api(world, "patch", `/sales/${await onlySale(world)}`, { contract_id: loaded.id });
  await expect
    .poll(async () => (await api<{ delivered: number }>(world, "get", `/contracts/${loaded.id}`)).delivered, {
      timeout: 30_000,
    })
    .toBeGreaterThan(0);
  await open(page, `/comercial/contratos/${loaded.id}`);
  await page.getByRole("button", { name: "Mais ações" }).click();
  await page.getByRole("menuitem", { name: "Remover" }).click();
  const steps = page.getByRole("alertdialog", { name: "Ainda não dá para remover" });
  await expect(steps.getByRole("listitem")).toHaveCount(2);
  await expect(steps.getByRole("listitem").nth(1)).toContainText("Tire as cargas do contrato");
  await expect(steps.getByRole("textbox")).toHaveCount(0);
  await checkAccessible(page);
  await picture(page, "g14-02-falta-desfazer");
});

test("asks why the harvest of an undone exit changes and keeps the reason in the audit", async ({ page }) => {
  test.setTimeout(180_000);
  const { world, soy, exit } = await customerWorld(page, "trocasafra");
  const older = await api<{ id: string }>(world, "post", "/harvests", {
    name: "Safra Antiga E2E",
    crop: "soybean",
    starts_on: dayInBrasilia(-500),
    ends_on: dayInBrasilia(-201),
  });
  await api(world, "post", "/movements", {
    kind: "entry",
    lines: [{ product_id: soy.productId, harvest_id: older.id, quantity: sacks(1000) }],
  });
  const id = await exit();
  const ticket = () =>
    api<{ stock_status: string; manual?: { approval?: { status: string; version: number } | null } | null }>(
      world,
      "get",
      `/tickets/${id}`,
    );
  await api(world, "post", `/tickets/${id}/revert`, { reason: "Saiu na safra errada." }, 200);
  await expect.poll(async () => (await ticket()).stock_status, { timeout: 30_000 }).toBe("reverted");

  await open(page, `/balanca/tickets/${id}`);
  await page.getByRole("button", { name: "Relançar no estoque" }).click();
  const dialog = page.getByRole("dialog", { name: /^Relançar o ticket .+ no estoque\?$/ });
  await dialog.getByRole("combobox", { name: /^Safra/ }).click();
  await page.getByRole("option", { name: /^Safra E2E/ }).click();
  await dialog.getByRole("button", { name: "Relançar no estoque" }).click();
  const reason = dialog.getByRole("textbox", { name: "Motivo da troca de safra" });
  await expect(reason).toHaveAttribute("aria-invalid", "true");
  expect((await ticket()).stock_status).toBe("reverted");
  await checkAccessible(page);
  await picture(page, "g14-03-motivo-da-safra");
  await reason.fill("Preferência do produtor");
  await dialog.getByRole("button", { name: "Relançar no estoque" }).click();
  await expect(dialog).toHaveCount(0);
  const { manual, stock_status } = await ticket();
  if (stock_status === "rejected" && manual?.approval?.status === "waiting") {
    await api(world, "post", `/manual-tickets/${id}/approve`, { version: manual.approval.version }, 200);
  }
  await expect.poll(async () => (await ticket()).stock_status, { timeout: 30_000 }).toBe("posted");

  let recordId: string | undefined;
  await expect
    .poll(
      async () => {
        const records = await api<{ id: string }[]>(world, "get", `/change-records?entity_id=${id}&per_page=100`);
        for (const record of records) {
          const detail = await api<unknown>(world, "get", `/change-records/${record.id}`);
          if (JSON.stringify(detail).includes("Preferência do produtor")) recordId = record.id;
        }
        return recordId;
      },
      { timeout: 60_000 },
    )
    .toBeDefined();
  await open(page, `/auditoria/alteracoes/${recordId}`);
  await expect(page.getByText("Preferência do produtor").locator("visible=true").first()).toBeVisible();
  await expect(page.getByText("Motivo", { exact: true }).locator("visible=true").first()).toBeVisible();
});

test("warns that the instalments end before a split sale's price changes", async ({ page }) => {
  test.setTimeout(150_000);
  const { world, soy, buyer, exit } = await customerWorld(page, "parcelasfim");
  await exit();
  const saleId = await onlySale(world);
  await api(world, "patch", `/sales/${saleId}`, { price_per_sack: 12_000 });
  const sale = () => api<{ title_id: string | null }>(world, "get", `/sales/${saleId}`);
  await expect.poll(async () => (await sale()).title_id, { timeout: 30_000 }).not.toBeNull();
  const bill = async (id: string) =>
    api<{ amount: number; version: number; installments: { amount: number; due_on: string }[] }>(
      world,
      "get",
      `/titles/${id}`,
    );
  const first = (await sale()).title_id!;
  const { amount, version } = await bill(first);
  const share = Math.floor(amount / 3);
  await api(world, "patch", `/titles/${first}`, {
    version,
    installments: [share, share, amount - 2 * share].map((part, index) => ({
      amount: part,
      due_on: dayInBrasilia(30 * (index + 1)),
    })),
  });
  await api(world, "post", "/contracts", {
    kind: "sale",
    number: "902/2026",
    partner_id: buyer.id,
    product_id: soy.productId,
    harvest_id: soy.harvestId,
    quantity: sacks(100),
    delivery_from: dayInBrasilia(-10),
    delivery_until: dayInBrasilia(60),
    pricing: "fixed",
    price_per_sack: 12_500,
    payment_modality: "on_delivery",
  });
  const lost = "Estava em 3 parcelas: a nova vem em uma só e pode ser dividida de novo na página da conta.";

  await open(page, `/comercial/vendas/${saleId}/dividir`);
  await expect(page.getByText(/^Esta divisão é uma sugestão/)).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Quantidade da linha 1, em kg" })).toHaveValue(/^6\.?000/);
  await page.getByRole("textbox", { name: /^Preço por saca da parte sem contrato/ }).fill("121,00");
  await expect(page.getByRole("listitem").filter({ hasText: lost })).toContainText("é estornada e feita de novo");
  expect((await bill(first)).installments).toHaveLength(3);
  await checkAccessible(page);
  await page.getByRole("button", { name: "Salvar divisão" }).click();
  const question = page.getByRole("alertdialog", { name: "Mudar a divisão desta venda?" });
  await expect(question).toContainText(lost);
  await checkAccessible(page);
  await picture(page, "g14-04-parcelas-acabam");
  await question.getByRole("button", { name: "Mudar a divisão" }).click();
  await expect(page.getByText("Divisão salva.").first()).toBeVisible();

  await expect.poll(async () => (await sale()).title_id, { timeout: 30_000 }).not.toBe(first);
  const made = await bill((await sale()).title_id!);
  expect(made.amount).toBe(2_823_333);
  expect(made.installments).toEqual([expect.objectContaining({ amount: made.amount, due_on: dayInBrasilia(30) })]);
  const { allocations } = await api<{ allocations: { quantity: number }[] }>(world, "get", `/sales/${saleId}`);
  expect(allocations.map((part) => part.quantity)).toEqual([sacks(100)]);
});
