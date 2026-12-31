import { expect, test, type Page } from "@playwright/test";

import { randomMobile } from "./support/documents";
import { company } from "./support/every-page";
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

type Commission = { status: string; value: number | null };
type Sale = { id: string; status: string; version: number };
type Purchase = { stock_movement_id: string | null; title_id: string | null };
type Invoice = { number: string; operation: string | null; operation_id: string | null };
type Ticket = { stock_status: string; scale_code: string; manual?: { approval?: { status: string } | null } | null };

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function choose(page: Page, field: RegExp, option: RegExp): Promise<void> {
  await page.getByRole("combobox", { name: field }).click();
  await page.getByRole("option", { name: option }).click();
  await expect(page.getByRole("listbox")).toHaveCount(0);
}

const commissionsOf = async (world: World, contractId: string) =>
  (await api<Commission[]>(world, "get", `/commissions?contract_id=${contractId}&per_page=100`)).map(
    ({ status, value }) => ({ status, value }),
  );

async function bills(world: World, partnerId: string, kind: "payable" | "receivable" = "payable") {
  const rows = await api<{ amount: number; open_amount: number }[]>(
    world,
    "get",
    `/titles?kind=${kind}&partner_id=${partnerId}&per_page=100`,
  );
  return rows.map(({ amount, open_amount }) => ({ amount, open_amount }));
}

test("removes a used fixation of a contract with a percentage broker and fixes it again", async ({ page }) => {
  test.setTimeout(240_000);
  const world = await newWorld(page, "fixacao");
  const soy = await grain(world);
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  const buyer = await newPartner(world, "Compradora E2E", "customer");
  const broker = await newPartner(world, "Corretora E2E", "broker");
  await api(world, "post", "/movements", { kind: "entry", lines: [{ ...line, quantity: sacks(1000) }] });
  await api(world, "post", "/movements", {
    kind: "exit",
    counterparty_id: buyer.id,
    lines: [{ ...line, quantity: sacks(500) }],
  });
  const sales = () => api<Sale[]>(world, "get", `/sales?buyer_id=${buyer.id}`);
  await expect.poll(async () => (await sales()).length, { timeout: 30_000 }).toBe(1);
  const [{ id: saleId }] = await sales();
  const sale = () => api<Sale>(world, "get", `/sales/${saleId}`);
  const contract = await api<{ id: string }>(world, "post", "/contracts", {
    kind: "sale",
    partner_id: buyer.id,
    ...line,
    quantity: sacks(1000),
    pricing: "to_be_fixed",
    payment_modality: "on_fixation",
    payment_term_days: 10,
    delivery_from: dayInBrasilia(-20),
    delivery_until: dayInBrasilia(60),
    brokerage: { broker_id: broker.id, rate: { kind: "percentage", value: "0.10" }, due_on: dayInBrasilia(30) },
  });
  await api(world, "put", `/sales/${saleId}/allocations`, {
    version: (await sale()).version,
    allocations: [{ contract_id: contract.id, quantity: sacks(500) }],
  });
  await api(world, "post", "/fixations", {
    contract_id: contract.id,
    fixed_on: dayInBrasilia(),
    price_per_sack: 10_000,
    quantity: sacks(500),
  });
  const commissions = () => commissionsOf(world, contract.id);
  const fixations = () => api<{ price_per_sack: number }[]>(world, "get", `/fixations?contract_id=${contract.id}`);
  await expect.poll(commissions, { timeout: 30_000 }).toEqual([{ status: "earned", value: 5_000 }]);

  await open(page, `/comercial/contratos/${contract.id}`);
  await page.getByRole("button", { name: /^Remover a fixação de / }).first().click();
  const removal = page.getByRole("alertdialog", { name: /^Remover a fixação de / });
  await removal.getByRole("textbox", { name: "Motivo da remoção" }).fill("Preço digitado errado");
  await checkAccessible(page);
  await removal.getByRole("button", { name: "Remover", exact: true }).click();
  await expect(page.getByText("Fixação removida.")).toBeVisible();

  expect(await fixations()).toEqual([]);
  await expect.poll(async () => (await sale()).status, { timeout: 30_000 }).toBe("pending");
  const released = await commissions();
  expect(released).toHaveLength(2);
  expect(released).toEqual(
    expect.arrayContaining([
      { status: "reversed", value: 5_000 },
      { status: "pending", value: null },
    ]),
  );

  await open(page, `/comercial/contratos/${contract.id}`);
  await page.getByRole("button", { name: "Registrar fixação" }).first().click();
  const fixing = page.getByRole("dialog", { name: "Registrar fixação" });
  await fixing.getByRole("textbox", { name: "Quantidade fixada" }).fill("500");
  await fixing.getByRole("textbox", { name: "Preço por saca (do comprador)" }).fill("120,00");
  await fixing.getByRole("button", { name: "Registrar fixação" }).click();
  await expect(page.getByText("Fixação registrada.")).toBeVisible();

  await expect.poll(async () => (await sale()).status, { timeout: 30_000 }).toBe("priced");
  expect((await bills(world, buyer.id, "receivable")).filter((bill) => bill.open_amount > 0)).toEqual([
    { amount: 6_000_000, open_amount: 6_000_000 },
  ]);
  const fixedAgain = await commissions();
  expect(fixedAgain).toHaveLength(2);
  expect(fixedAgain).toEqual(
    expect.arrayContaining([
      { status: "reversed", value: 5_000 },
      { status: "earned", value: 6_000 },
    ]),
  );
  await open(page, `/financeiro/comissoes?contrato=${contract.id}&periodo=todos`);
  await expect(page.getByText("Estornada").locator("visible=true").first()).toBeVisible();
  await checkAccessible(page);
  await picture(page, "g9-01-fixacao-refeita");
});

async function paidBroker(world: World) {
  const soy = await grain(world);
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const old = await newPartner(world, "Corretora Antiga E2E", "broker");
  const next = await newPartner(world, "Corretora Nova E2E", "broker");
  await api(world, "post", "/movements", {
    kind: "entry",
    lines: [{ ...line, owner_id: producer.id, quantity: sacks(200) }],
  });
  const contract = await api<{ id: string }>(world, "post", "/contracts", {
    kind: "purchase",
    partner_id: producer.id,
    ...line,
    quantity: sacks(1000),
    pricing: "fixed",
    price_per_sack: 10_000,
    payment_modality: "on_delivery",
    delivery_from: dayInBrasilia(-20),
    delivery_until: dayInBrasilia(60),
    brokerage: { broker_id: old.id, rate: { kind: "per_sack", value: 50 }, due_on: dayInBrasilia(30) },
  });
  await api(world, "post", "/purchases", {
    ...line,
    producer_id: producer.id,
    quantity: sacks(200),
    purchased_on: dayInBrasilia(),
    producer_note: "with_note",
    contract: { contract_id: contract.id },
  });
  await expect
    .poll(() => bills(world, old.id), { timeout: 30_000 })
    .toEqual([{ amount: 10_000, open_amount: 10_000 }]);
  const till = await api<{ id: string }>(world, "post", "/accounts", {
    name: "Caixa E2E",
    kind: "cash",
    opening_balance: 1_000_000,
    opening_on: dayInBrasilia(-1),
  });
  const [bill] = await api<{ id: string }[]>(world, "get", `/titles?kind=payable&partner_id=${old.id}`);
  await api(world, "post", "/settlements", {
    title_id: bill.id,
    installment_number: 1,
    account_id: till.id,
    amount: 4_000,
    settled_on: dayInBrasilia(),
  });
  return { contractId: contract.id, old: old.id, next: next.id };
}

for (const [choice, passed] of [
  ["Passar para o novo corretor", [{ amount: 6_000, open_amount: 6_000 }]],
  ["Não pagar", []],
] as const) {
  test(`replaces a partly paid broker with "${choice}"`, async ({ page }) => {
    test.setTimeout(180_000);
    const world = await newWorld(page, "troca");
    const { contractId, old, next } = await paidBroker(world);

    await open(page, `/comercial/contratos/${contractId}/editar`);
    await choose(page, /^Corretor/, /^Corretora Nova E2E/);
    await page.getByRole("button", { name: "Salvar", exact: true }).click();
    const dialog = page.getByRole("alertdialog", { name: "O corretor já recebeu parte" });
    await expect(dialog).toContainText("60,00");
    await dialog.getByRole("radio", { name: choice }).check();
    await dialog.getByRole("textbox", { name: "Motivo" }).fill("Troca combinada");
    await checkAccessible(page);
    await dialog.getByRole("button", { name: "Continuar", exact: true }).click();
    await expect(page).toHaveURL(new RegExp(`/comercial/contratos/${contractId}$`));

    await expect.poll(() => bills(world, old), { timeout: 30_000 }).toEqual([{ amount: 4_000, open_amount: 0 }]);
    await expect.poll(() => bills(world, next), { timeout: 30_000 }).toEqual(passed);
    await expect(page.getByText("Corretora Nova E2E").first()).toBeVisible();
    await checkAccessible(page);
    await picture(page, `g9-02-corretor-trocado-${passed.length}`);
  });
}

const SUPPLIER_CNPJ = "11222333000181";

function note(number: number, recipient: string) {
  const day = dayInBrasilia(-1);
  const serial = String(number).padStart(9, "0");
  const body = `41${day.slice(2, 4)}${day.slice(5, 7)}${SUPPLIER_CNPJ}55001${serial}1${serial.slice(1)}`;
  const sum = [...body].reverse().reduce((total, digit, index) => total + Number(digit) * ((index % 8) + 2), 0);
  const key = `${body}${11 - (sum % 11) >= 10 ? 0 : 11 - (sum % 11)}`;
  const tag = recipient.length === 11 ? "CPF" : "CNPJ";
  const xml = `<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><NFe><infNFe Id="NFe${key}" versao="4.00">
<ide><cUF>41</cUF><mod>55</mod><serie>1</serie><nNF>${number}</nNF><dhEmi>${day}T10:30:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb></ide>
<emit><CNPJ>${SUPPLIER_CNPJ}</CNPJ><xNome>Fornecedor Exemplo</xNome><enderEmit><xLgr>Rua A</xLgr><nro>10</nro><xBairro>Centro</xBairro><cMun>4106902</cMun><xMun>Curitiba</xMun><UF>PR</UF><CEP>80000000</CEP></enderEmit><IE>9087654321</IE></emit>
<dest><${tag}>${recipient}</${tag}><xNome>Cerealista Exemplo</xNome></dest>
<total><ICMSTot><vNF>24000.00</vNF></ICMSTot></total>
</infNFe></NFe></nfeProc>`;
  return { name: `nota-${number}.xml`, mimeType: "text/xml", buffer: Buffer.from(xml) };
}

async function uploaded(page: Page, files: ReturnType<typeof note>[]): Promise<string> {
  await open(page, "/fiscal/importar");
  await page.locator('input[type="file"]').setInputFiles(files);
  await expect(page).toHaveURL(/\/fiscal\/importar\/[0-9a-f-]{36}$/, { timeout: 60_000 });
  const keep = page.getByRole("checkbox", { name: /Manter esta nota marcada como/ });
  await expect(keep).toHaveCount(files.length, { timeout: 60_000 });
  return page.url().split("/").at(-1) ?? "";
}

test("suggests no purchase to two equal notes, and links the one imported alone", async ({ page }) => {
  test.setTimeout(240_000);
  const world = await newWorld(page, "notas");
  const companies = await api<{ id: string; document: string }[]>(world, "get", "/companies");
  const recipient = companies.find((company) => company.id === world.companyId)?.document.replace(/\D/g, "") ?? "";
  const soy = await grain(world);
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  const producer = await api<{ id: string }>(world, "post", "/partners", {
    name: "Fornecedor Exemplo",
    document: SUPPLIER_CNPJ,
    phone: `+55${randomMobile()}`,
    types: ["producer"],
  });
  await api(world, "post", "/movements", {
    kind: "entry",
    lines: [{ ...line, owner_id: producer.id, quantity: sacks(200) }],
  });
  await api(world, "post", "/board-prices", { product_id: soy.productId, price_per_sack: 12_000 });
  const { id: purchaseId } = await api<{ id: string }>(world, "post", "/purchases", {
    ...line,
    producer_id: producer.id,
    quantity: sacks(200),
    purchased_on: dayInBrasilia(),
    producer_note: "with_note",
    spot_price: {},
  });
  await expect
    .poll(async () => (await api<Purchase>(world, "get", `/purchases/${purchaseId}`)).stock_movement_id, {
      timeout: 30_000,
    })
    .not.toBeNull();
  const suggestion = page.getByText(/^Sugestão: Compra/);

  const both = await uploaded(page, [note(4821, recipient), note(4822, recipient)]);
  await expect(suggestion).toHaveCount(0);
  await checkAccessible(page);
  await picture(page, "g9-03-duas-notas-sem-sugestao");
  const discarded = await world.request.delete(`${API_URL}/invoice-imports/${both}`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
  });
  expect(discarded.ok(), await discarded.text()).toBe(true);

  await uploaded(page, [note(4821, recipient)]);
  await expect(suggestion.first()).toBeVisible();
  await page.getByRole("checkbox", { name: /Manter esta nota marcada como/ }).check();
  await page.getByRole("button", { name: "Importar 1 nota", exact: true }).click();
  const confirmation = page.getByRole("dialog", { name: "Importar 1 nota?" });
  await confirmation.getByRole("button", { name: "Importar 1 nota", exact: true }).click();
  await expect(page.getByRole("heading", { name: /Importação concluída/ })).toBeVisible({ timeout: 60_000 });
  await page.getByRole("button", { name: "Vincular a nota 4821 a Compra" }).click();
  await expect(page.getByRole("region", { name: "Arquivos do lote" }).getByText("Vinculada a Compra")).toBeVisible();

  await expect
    .poll(async () =>
      (await api<Invoice[]>(world, "get", "/invoices?per_page=100")).map(({ number, operation, operation_id }) => ({
        number,
        operation,
        operation_id,
      })),
    )
    .toEqual([{ number: "4821", operation: "purchase", operation_id: purchaseId }]);

  await open(page, `/fiscal/notas/anexar?operacao=purchase&operacao_id=${purchaseId}`);
  await page.getByLabel("XML da nota (opcional)").setInputFiles(note(4822, recipient));
  await page.getByRole("button", { name: "Continuar" }).click();
  await expect(
    page.getByText("Esta compra já tem a nota 4821. Se esta é de outra carga, pode ligar também."),
  ).toBeVisible();

  await open(page, `/fiscal/notas/anexar?operacao=purchase&operacao_id=${purchaseId}`);
  await page.getByLabel("XML da nota (opcional)").setInputFiles(note(4821, recipient));
  await page.getByRole("button", { name: "Continuar" }).click();
  await page.getByRole("button", { name: "Anexar nota" }).click();
  await expect(page.getByText("A nota 4821 já está no sistema, ligada a esta compra.")).toBeVisible({ timeout: 30_000 });
  await expect(page.getByRole("link", { name: "Abrir a nota 4821" })).toBeVisible();
});

test("keeps a member's typed ticket out of the stock until the owner approves it", async ({ page, browser }) => {
  test.setTimeout(240_000);
  const world = await newWorld(page, "membro");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const clerk = await newMember(browser, world, ["ticket:read", "manual_ticket:create", "ticket:update"]);
  const asClerk: World = { ...world, request: clerk.page.context().request };
  const typed = (gross_weight_kg: number, tractor_plate: string) =>
    api<{ id: string }>(asClerk, "post", "/manual-tickets", {
      direction: "inbound",
      product_id: soy.productId,
      partners: { producer: producer.id },
      gross_weight_kg,
      tare_weight_kg: 10_000,
      second_weighing_at: new Date(Date.now() - 60_000).toISOString(),
      tractor_plate,
    });
  const good = await typed(30_000, "ABC1D23");
  const wrong = await typed(31_000, "DEF4G56");
  const ticket = (id: string) => api<Ticket>(world, "get", `/tickets/${id}`);
  const stock = async () =>
    (await api<{ product_id: string; quantity: number }[]>(world, "get", "/stock-balances?per_page=100"))
      .filter((row) => row.product_id === soy.productId)
      .reduce((sum, row) => sum + row.quantity, 0);
  for (const { id } of [good, wrong]) {
    await expect.poll(async () => (await ticket(id)).manual?.approval?.status, { timeout: 30_000 }).toBe("waiting");
  }
  expect(await stock()).toBe(0);

  await open(clerk.page, `/balanca/tickets/${good.id}`);
  await expect(clerk.page.getByText(/Peça ao dono ou a quem tem a permissão/)).toBeVisible();
  await expect(clerk.page.getByRole("button", { name: "Aprovar", exact: true })).toHaveCount(0);
  await checkAccessible(clerk.page);
  await clerk.page.context().close();

  const { scale_code: goodCode } = await ticket(good.id);
  await open(page, `/balanca/tickets/${good.id}`);
  await page.getByRole("button", { name: "Aprovar", exact: true }).click();
  await page
    .getByRole("alertdialog", { name: `Aprovar o ticket manual ${goodCode}?` })
    .getByRole("button", { name: "Aprovar", exact: true })
    .click();
  await expect.poll(async () => (await ticket(good.id)).stock_status, { timeout: 30_000 }).toBe("posted");
  expect(await stock()).toBe(20_000_000);

  const { scale_code: wrongCode } = await ticket(wrong.id);
  await open(page, `/balanca/tickets/${wrong.id}`);
  await page.getByRole("button", { name: "Recusar ticket", exact: true }).click();
  const refusal = page.getByRole("alertdialog", { name: `Recusar o ticket manual ${wrongCode}?` });
  await refusal.getByRole("textbox", { name: "Motivo da recusa" }).fill("Peso diferente do papel");
  await refusal.getByRole("button", { name: "Recusar ticket", exact: true }).click();
  await expect(page.getByText("Um responsável recusou este ticket. Ele não entra no estoque.")).toBeVisible();
  expect((await ticket(wrong.id)).manual?.approval?.status).toBe("refused");
  expect((await ticket(wrong.id)).stock_status).not.toBe("posted");
  expect(await stock()).toBe(20_000_000);
  await picture(page, "g9-04-ticket-recusado");
});

type Entry = {
  account_id: string;
  direction: string;
  amount: number;
  occurred_on: string;
  description: string;
  origin: string;
  planting_id: string | null;
};

const MONTH = monthsAgo(1);
const FEE_DAY = `${MONTH}-15`;

async function statementWithFees(world: World, memos: string[]) {
  const account = await api<{ id: string }>(world, "post", "/accounts", {
    name: "Banco Exemplo",
    kind: "bank",
    bank: { bank_code: "748", branch: "0101", number: "23456-7" },
    opening_balance: 100_000,
    opening_on: `${monthsAgo(2)}-01`,
  });
  await api(world, "post", "/categories", { name: "Tarifa E2E", kind: "expense" });
  const [year, month] = MONTH.split("-").map(Number);
  const day = (of: number) => `${MONTH.replace("-", "")}${String(of).padStart(2, "0")}000000[-3:GMT]`;
  const lastDay = new Date(Date.UTC(year!, month!, 0)).getUTCDate();
  const fees = memos.map(
    (memo, index) =>
      `<STMTTRN>\n<TRNTYPE>DEBIT</TRNTYPE>\n<DTPOSTED>${day(15)}</DTPOSTED>\n<TRNAMT>-35.00</TRNAMT>\n` +
      `<FITID>9000000000${index}</FITID>\n<MEMO>${memo}</MEMO>\n</STMTTRN>\n`,
  );
  const balance = 1000 - 35 * memos.length;
  const ofx =
    "OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\nSECURITY:NONE\nENCODING:USASCII\nCHARSET:1252\nCOMPRESSION:NONE\n" +
    "OLDFILEUID:NONE\nNEWFILEUID:NONE\n\n<OFX>\n<BANKMSGSRSV1>\n<STMTTRNRS>\n<TRNUID>1</TRNUID>\n<STMTRS>\n" +
    "<CURDEF>BRL</CURDEF>\n<BANKACCTFROM>\n<BANKID>748</BANKID>\n<ACCTID>0000000101234567</ACCTID>\n" +
    "<ACCTTYPE>CHECKING</ACCTTYPE>\n</BANKACCTFROM>\n<BANKTRANLIST>\n" +
    `<DTSTART>${day(1)}</DTSTART>\n<DTEND>${day(lastDay)}</DTEND>\n${fees.join("")}</BANKTRANLIST>\n` +
    `<LEDGERBAL>\n<BALAMT>${balance}.00</BALAMT>\n<DTASOF>${day(lastDay)}</DTASOF>\n</LEDGERBAL>\n` +
    "</STMTRS>\n</STMTTRNRS>\n</BANKMSGSRSV1>\n</OFX>\n";
  const sent = await world.request.post(`${API_URL}/accounts/${account.id}/statements/${MONTH}`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
    multipart: { file: { name: "extrato.ofx", mimeType: "application/octet-stream", buffer: Buffer.from(ofx) } },
  });
  expect(sent.status(), await sent.text()).toBe(201);
  return {
    path: `/financeiro/fechamento/${MONTH}/${account.id}`,
    accountId: account.id,
    entries: () => api<Entry[]>(world, "get", `/transactions?account_id=${account.id}&per_page=100`),
  };
}

const lineOf = (page: Page, memo: string) =>
  page.getByRole("row").filter({ hasText: memo }).getByRole("button", { name: /^Lançar \d/ });

const postFee = async (page: Page, memo: string) => {
  await lineOf(page, memo).click();
  await choose(page, /^Categoria/, /^Tarifa E2E/);
  await page.getByRole("button", { name: "Lançar saída", exact: true }).click();
};

test("posts each of two equal fees of the statement once, also after one is separated", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "extrato");
  const statement = await statementWithFees(world, ["TARIFA PACOTE", "TARIFA TED"]);
  const dialog = page.getByRole("dialog", { name: "Lançar do extrato" });

  await open(page, statement.path);
  await postFee(page, "TARIFA PACOTE");
  await expect(page.getByText(/Lançado e conciliado\. Diferença [−-]R\$\s35,00\./).first()).toBeVisible();
  await expect(dialog).toBeHidden();
  expect(await statement.entries()).toHaveLength(1);
  await page.getByRole("button", { name: /^Conciliados/ }).click();
  await expect(page.getByText("Manual", { exact: true })).toHaveCount(1);
  await checkAccessible(page);
  await picture(page, "g15-05-extrato-1280");
  await page.setViewportSize({ width: 390, height: 800 });
  expect(
    await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
    "page wider than the window at 390 px",
  ).toBeLessThanOrEqual(1);
  await picture(page, "g15-06-extrato-390");
  await page.setViewportSize({ width: 1280, height: 800 });

  await page.getByRole("button", { name: "Desfazer conciliação" }).click();
  await expect(page.getByText("Conciliação desfeita.").first()).toBeVisible();
  await expect(page.getByRole("row", { name: /TARIFA TED .*Automática/ })).toBeVisible();
  await postFee(page, "TARIFA PACOTE");
  await expect(page.getByText(/Lançado e conciliado\. Diferença R\$\s0,00\./).first()).toBeVisible();
  const entries = await statement.entries();
  expect(entries).toHaveLength(2);
  for (const entry of entries) {
    expect(entry).toMatchObject({
      account_id: statement.accountId,
      direction: "out",
      amount: 3_500,
      occurred_on: FEE_DAY,
      origin: "manual",
    });
  }
});

test("refuses to post again a line whose entry was posted and then separated", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await newWorld(page, "extrato-separado");
  const statement = await statementWithFees(world, ["TARIFA PACOTE"]);
  const dialog = page.getByRole("dialog", { name: "Lançar do extrato" });

  await open(page, statement.path);
  await postFee(page, "TARIFA PACOTE");
  await expect(page.getByText(/Lançado e conciliado\. Diferença R\$\s0,00\./).first()).toBeVisible();
  await expect(dialog).toBeHidden();
  await page.getByRole("button", { name: /^Conciliados/ }).click();
  await page.getByRole("button", { name: "Desfazer conciliação" }).click();
  await expect(page.getByText("Conciliação desfeita.").first()).toBeVisible();
  await postFee(page, "TARIFA PACOTE");
  await expect(
    dialog.getByText(/^Já existe um lançamento de R\$\s35,00 em .+ que foi separado desta linha\./),
  ).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Lançar saída", exact: true })).toBeDisabled();
  await checkAccessible(page);
  await dialog.getByRole("button", { name: "Cancelar", exact: true }).click();
  await expect(dialog).toBeHidden();
  expect(await statement.entries()).toHaveLength(1);
});

test("posts a fee of a farm's statement on a field of the harvest", async ({ page }) => {
  test.setTimeout(120_000);
  const farm = await company(page, "farm");
  const { harvestId } = await grain(farm);
  const property = await api<{ id: string }>(farm, "post", "/properties", { name: "Sítio E2E" });
  const field = await api<{ id: string }>(farm, "post", "/fields", {
    name: "Talhão E2E",
    property_id: property.id,
    area_m2: 242_000,
  });
  const planting = await api<{ id: string }>(farm, "post", "/plantings", {
    field_id: field.id,
    harvest_id: harvestId,
    planted_area_m2: 242_000,
  });
  const statement = await statementWithFees(farm, ["TARIFA PACOTE"]);

  await open(page, statement.path);
  await lineOf(page, "TARIFA PACOTE").click();
  await choose(page, /^Categoria/, /^Tarifa E2E/);
  await page.getByRole("button", { name: "Mais detalhes (opcional)" }).click();
  await choose(page, /^Talhão/, /Talhão E2E/);
  await page.getByRole("button", { name: "Lançar saída", exact: true }).click();
  await expect(page.getByText(/Lançado e conciliado\. Diferença R\$\s0,00\./).first()).toBeVisible();
  expect(await statement.entries()).toMatchObject([
    { amount: 3_500, occurred_on: FEE_DAY, planting_id: planting.id },
  ]);
});
