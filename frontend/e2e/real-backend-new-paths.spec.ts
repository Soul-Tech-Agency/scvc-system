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

type Ticket = { scale_code: string; stock_status: string; manual?: { approval?: { status: string; version: number } | null } | null };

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
  const ticket = () => api<Ticket>(world, "get", `/tickets/${id}`);
  const { manual } = await ticket();
  if (manual?.approval?.status === "waiting") {
    await api(world, "post", `/manual-tickets/${id}/approve`, { version: manual.approval.version }, 200);
  }
  await expect.poll(async () => (await ticket()).stock_status, { timeout: 30_000 }).toBe("posted");
  return { id, code: (await ticket()).scale_code };
}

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

test("ties a producer's note to an entry ticket from both pages without touching stock, purchase or bills", async ({
  page,
}) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "notaticket");
  const soy = await grain(world);
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  const document = randomCpf();
  const producer = await api<{ id: string }>(world, "post", "/partners", {
    name: "Produtor E2E",
    document,
    phone: `+55${randomMobile()}`,
    types: ["producer"],
  });
  const entry = { direction: "inbound", product_id: soy.productId, partners: { producer: producer.id } };
  const first = await approvedTicket(world, { ...entry, gross_weight_kg: 30_000, tractor_plate: "ABC1D23" });
  const second = await approvedTicket(world, { ...entry, gross_weight_kg: 25_000, tractor_plate: "DEF4G56" });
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
    spot_price: {},
  });
  const purchase = () =>
    api<{ quantity: number; status: string; net_value: number | null; stock_movement_id: string | null }>(
      world,
      "get",
      `/purchases/${purchaseId}`,
    );
  const bills = () =>
    api<{ id: string; amount: number; open_amount: number }[]>(world, "get", "/titles?kind=payable&per_page=100");
  await expect.poll(async () => (await purchase()).stock_movement_id, { timeout: 30_000 }).not.toBeNull();
  await expect.poll(async () => (await bills()).length, { timeout: 30_000 }).toBe(1);

  const companies = await api<{ id: string; document: string }[]>(world, "get", "/companies");
  const own = companies.find((company) => company.id === world.companyId)?.document.replace(/\D/g, "") ?? "";
  const imported = await world.request.post(`${API_URL}/invoices`, {
    headers: headers(world),
    multipart: { operation: "purchase", operation_id: purchaseId, xml: note(document, own) },
  });
  expect(imported.status(), await imported.text()).toBe(201);
  const noteId = ((await imported.json()) as { data: { id: string } }).data.id;

  const untouched = async () => {
    const balances = await api<{ product_id: string; owner_id: string | null; harvest_id: string | null; quantity: number }[]>(
      world,
      "get",
      "/stock-balances?per_page=100",
    );
    const { quantity, status, net_value, stock_movement_id } = await purchase();
    return {
      balances: balances.map((row) => [row.product_id, row.owner_id, row.harvest_id, row.quantity].join()).sort(),
      purchase: { quantity, status, net_value, stock_movement_id },
      bills: (await bills()).map((bill) => [bill.id, bill.amount, bill.open_amount]),
    };
  };
  const before = await untouched();
  const tied = async () =>
    (await api<{ ticket: { code: string } | null }>(world, "get", `/invoices/${noteId}`)).ticket?.code ?? null;
  const ticketLink = (code: string, kg: string) =>
    page.getByRole("link", { name: new RegExp(`^Ticket ${code} · \\d{2}/\\d{2}/\\d{4} · ${kg}\\skg$`) });
  const choose = async (code: string) => {
    const dialog = page.getByRole("dialog", { name: "Ligar a um ticket" });
    await dialog.getByRole("radio", { name: new RegExp(`^Ticket ${code} · `) }).click();
    await checkAccessible(page);
    await dialog.getByRole("button", { name: "Ligar a nota" }).click();
    await expect(dialog).toHaveCount(0);
  };
  const untie = async (code: string) => {
    await page.getByRole("button", { name: "Mais ações" }).click();
    await page.getByRole("menuitem", { name: "Desligar do ticket" }).click();
    const confirm = page.getByRole("alertdialog", { name: `Desligar a nota do ticket ${code}?` });
    await confirm.getByRole("button", { name: "Desligar do ticket" }).click();
    await expect(confirm).toHaveCount(0);
  };

  await open(page, `/fiscal/notas/${noteId}`);
  await page.getByRole("button", { name: "Ligar a um ticket" }).click();
  await choose(first.code);
  await expect(ticketLink(first.code, "20\\.000")).toBeVisible();
  expect(await tied()).toBe(first.code);
  expect(await untouched()).toEqual(before);
  await picture(page, "g12-01-nota-ligada");

  await page.getByRole("button", { name: "Mais ações" }).click();
  await page.getByRole("menuitem", { name: "Trocar ticket" }).click();
  await choose(second.code);
  await expect(ticketLink(second.code, "15\\.000")).toBeVisible();
  expect(await tied()).toBe(second.code);

  await untie(second.code);
  await expect(page.getByRole("button", { name: "Ligar a um ticket" })).toBeVisible();
  expect(await tied()).toBeNull();
  expect(await untouched()).toEqual(before);

  await open(page, `/balanca/tickets/${first.id}`);
  await page.getByRole("button", { name: "Ligar a uma nota" }).click();
  const dialog = page.getByRole("dialog", { name: "Ligar a uma nota" });
  await dialog.getByRole("radio", { name: /^Nota 4821 · / }).click();
  await checkAccessible(page);
  await dialog.getByRole("button", { name: "Ligar a nota" }).click();
  await expect(page.getByText(`Nota 4821 ligada ao ticket ${first.code}.`).first()).toBeVisible();
  const noteLink = page.getByRole("link", { name: /^Nota 4821 · Produtor E2E · / });
  await expect(noteLink).toBeFocused();
  await expect(page.getByRole("button", { name: "Ligar a uma nota" })).toHaveCount(0);
  expect(await tied()).toBe(first.code);
  expect(await untouched()).toEqual(before);

  await noteLink.click();
  await expect(ticketLink(first.code, "20\\.000")).toBeVisible();
  await untie(first.code);
  expect(await tied()).toBeNull();
  expect(await untouched()).toEqual(before);
});

test("shows the owner, and nobody else, an old exit that would change harvest", async ({ page, browser }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "saidaantiga");
  const soy = await grain(world);
  const older = await api<{ id: string }>(world, "post", "/harvests", {
    name: "Safra Antiga E2E",
    crop: "soybean",
    starts_on: dayInBrasilia(-500),
    ends_on: dayInBrasilia(-201),
  });
  const enter = (harvest_id: string, occurred_at?: string) =>
    api(world, "post", "/movements", {
      kind: "entry",
      occurred_at,
      lines: [{ product_id: soy.productId, harvest_id, quantity: sacks(1000) }],
    });
  await enter(soy.harvestId);
  const buyer = await newPartner(world, "Compradora E2E", "customer");
  const exit = await approvedTicket(world, {
    direction: "outbound",
    product_id: soy.productId,
    own_stock: true,
    partners: { customer: buyer.id },
    gross_weight_kg: 30_000,
    tractor_plate: "ABC1D23",
  });
  // Registered after the exit and dated before it: by today's rule the exit would leave this harvest.
  await enter(older.id, new Date(Date.now() - 5 * 86_400_000).toISOString());
  const soldAfter = async () => {
    const report = await api<{ balances: { sold_after: number | null }[] }>(world, "get", "/movements/old-exits");
    return report.balances.map((balance) => balance.sold_after);
  };
  await expect.poll(soldAfter, { timeout: 30_000 }).toContain(20_000_000);

  await open(page, "/estoque/safras");
  await page.getByRole("link", { name: "Saídas antigas e a safra" }).click();
  await expect(page.getByRole("heading", { level: 2, name: "1 saída mudaria de safra" })).toBeVisible();
  const changes = page.getByRole("table", { name: "Saídas que mudariam de safra" });
  await expect(changes).toContainText(`Ticket ${exit.code}`);
  await expect(changes).toContainText(/333,33\ssc de Safra Antiga E2E/);
  const balances = page.getByRole("table", { name: "O que muda em cada safra" });
  await expect(balances).toContainText(/666,67\ssc/);
  await expect(balances).toContainText(/0,00\ssc → para 333,33\ssc/);
  await checkAccessible(page);
  await picture(page, "g12-02-saidas-antigas");

  const member = await newMember(browser, world, ["harvest:read", "movement:read"]);
  await open(member.page, "/estoque/safras");
  await expect(member.page.getByRole("heading", { level: 1, name: "Safras" })).toBeVisible();
  await expect(member.page.getByText("Safra Antiga E2E").first()).toBeVisible();
  await expect(member.page.getByRole("link", { name: "Saídas antigas e a safra" })).toHaveCount(0);
  await open(member.page, "/estoque/safras/saidas-antigas");
  await expect(
    member.page.getByRole("heading", { name: "Sem permissão para ver esta página" }),
  ).toBeVisible();
  await expect(member.page.getByText(`Ticket ${exit.code}`)).toHaveCount(0);
  const refused = await member.page.context().request.get(`${API_URL}/movements/old-exits`, {
    headers: headers(world),
  });
  expect(refused.status()).toBe(403);
  await member.page.context().close();
});

test("unticks only the permission that a key was refused, and saving again works", async ({ page, browser }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "chaverecusa");
  const held = ["integration_key:create", "ticket:create", "ticket:read", "partner:read"];
  const member = await newMember(browser, world, [...held, "manual_ticket:manage"]);

  await open(member.page, "/chaves-de-integracao/nova");
  const name = member.page.getByRole("textbox", { name: "Nome da chave" });
  await name.fill("Balança E2E");
  const partners = member.page.getByRole("checkbox", { name: "Ver Parceiros", exact: true });
  const tickets = member.page.getByRole("checkbox", { name: "Criar Tickets", exact: true });
  await partners.click();
  await tickets.click();
  await expect(tickets).toBeChecked();
  // The open form still believes the member approves tickets; the server no longer does.
  await api(world, "patch", `/members/${member.memberId}`, { permissions: held });
  await member.page.getByRole("button", { name: "Criar chave" }).click();

  const refusal = member.page.getByRole("alert").filter({ hasText: "entra no estoque sem aprovação" });
  await expect(refusal).toBeVisible();
  await expect(refusal).toBeFocused();
  const refusalBox = await refusal.boundingBox();
  const permissionBox = await partners.boundingBox();
  expect(refusalBox!.y).toBeLessThan(permissionBox!.y);
  await expect(partners).toBeChecked();
  await expect(tickets).not.toBeChecked();
  await expect(member.page.getByText(/Criar. em Tickets foi desmarcado\./)).toBeVisible();
  await expect(name).toHaveValue("Balança E2E");
  const keys = () => api<unknown[]>(world, "get", "/integration-keys");
  expect(await keys()).toEqual([]);
  await checkAccessible(member.page);
  await picture(member.page, "g12-03-recusa-da-chave");
  await member.page.getByRole("button", { name: "Criar chave" }).click();
  await expect.poll(async () => (await keys()).length).toBe(1);
  await member.page.context().close();
});

test("covers a producer's missing grain from the menu of Saldos, and warns who opens the same address again", async ({
  page,
}) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "cobrirsaldo");
  const soy = await grain(world);
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  const producer = await newPartner(world, "Produtor E2E", "producer");
  await api(world, "post", "/movements", { kind: "entry", lines: [{ ...line, quantity: sacks(1000) }] });
  await api(world, "post", "/movements", {
    kind: "exit",
    confirm_negative_balance: true,
    lines: [{ ...line, owner_id: producer.id, quantity: sacks(50) }],
  });
  const row = page.getByRole("row").filter({ hasText: "Produtor E2E" });
  const covered = page.getByText("O saldo de quem recebe já não está negativo. Confira antes de registrar.");
  const fill = async () => {
    const next = page.getByRole("button", { name: "Continuar", exact: true });
    const picker = (side: "De" | "Para", name: "Dono" | "Safra") =>
      page.getByRole("group", { name: side, exact: true }).getByRole("combobox", { name, exact: true });
    await page.getByRole("radio", { name: "Correção de dono ou safra" }).check();
    await next.click();
    await expect(page.getByRole("textbox", { name: "Quantidade" })).toHaveValue("3000");
    await picker("De", "Dono").click();
    await page.getByRole("option", { name: "Estoque da companhia" }).click();
    await expect(picker("De", "Safra")).toContainText("Safra E2E");
    await next.click();
    await expect(picker("Para", "Dono")).toContainText("Produtor E2E");
    await expect(picker("Para", "Safra")).toContainText("Safra E2E");
    await page.getByRole("textbox", { name: "Motivo", exact: true }).fill("Lançado no dono errado");
  };

  await open(page, "/estoque/saldos?safra=todas");
  await expect(row).toContainText("Saldo negativo");
  await page.getByRole("button", { name: "Ações de Soja E2E, Produtor E2E, Safra E2E" }).click();
  await page.getByRole("menuitem", { name: "Registrar transferência" }).click();
  await expect(page).toHaveURL(/\/estoque\/movimentos\/novo\?/);
  const address = page.url();
  await fill();
  await checkAccessible(page);
  await picture(page, "g12-04-cobrir-saldo-negativo");
  await expect(covered).toHaveCount(0);
  await page.getByRole("button", { name: "Registrar transferência", exact: true }).click();
  await expect(page).toHaveURL(/\/estoque\/movimentos$/);

  await open(page, "/estoque/saldos?safra=todas&zerados=true");
  await expect(row).toBeVisible();
  await expect(row).not.toContainText("Saldo negativo");

  await open(page, address);
  await fill();
  await expect(covered).toBeVisible();
  await checkAccessible(page);
});
