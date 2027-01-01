import { expect, test, type Page } from "@playwright/test";

import { randomCpf, randomMobile } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { BACKEND_LOG } from "./support/real-backend";
import {
  api,
  checkAccessible,
  dayInBrasilia,
  grain,
  newMember,
  newWorld,
  picture,
  sacks,
  type World,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const HAS_PURCHASE = "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra.";
const OPEN_PURCHASE = "Registrar compra de grão a partir da nota";
const OPEN_BILL = "Criar conta a pagar a partir das duplicatas";

type Purchase = {
  id: string;
  status: string;
  quantity: number;
  title_id: string | null;
  stock_movement_id: string | null;
  producer_note: string | null;
  fiscal_note?: { invoice_id: string; number: string } | null;
};
type Invoice = { id: string; number: string; operation: string | null; operation_id: string | null };
type Ticket = {
  stock_status: string;
  scale_code: string;
  manual?: { approval?: { status: string; version: number } | null } | null;
};

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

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

function note(issuer: string, recipient: string) {
  const day = dayInBrasilia(-1);
  const serial = "000004821";
  const body = `41${day.slice(2, 4)}${day.slice(5, 7)}${issuer.padStart(14, "0")}55001${serial}1${serial.slice(1)}`;
  const sum = [...body].reverse().reduce((total, digit, index) => total + Number(digit) * ((index % 8) + 2), 0);
  const key = `${body}${11 - (sum % 11) >= 10 ? 0 : 11 - (sum % 11)}`;
  const tag = recipient.length === 11 ? "CPF" : "CNPJ";
  const xml = `<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><NFe><infNFe Id="NFe${key}" versao="4.00">
<ide><cUF>41</cUF><mod>55</mod><serie>1</serie><nNF>4821</nNF><dhEmi>${day}T10:30:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb></ide>
<emit><CPF>${issuer}</CPF><xNome>Produtor E2E</xNome><enderEmit><xLgr>Rua A</xLgr><nro>10</nro><xBairro>Centro</xBairro><cMun>4106902</cMun><xMun>Curitiba</xMun><UF>PR</UF><CEP>80000000</CEP></enderEmit><IE>9087654321</IE></emit>
<dest><${tag}>${recipient}</${tag}><xNome>Cerealista Exemplo</xNome></dest>
<det nItem="1"><prod><cProd>soja</cProd><xProd>Soja em grão</xProd><NCM>12019000</NCM><CFOP>5101</CFOP><uCom>KG</uCom><qCom>12000.0000</qCom><vUnCom>2.0000000000</vUnCom><vProd>24000.00</vProd></prod><imposto><ICMS><ICMS40><orig>0</orig><CST>41</CST></ICMS40></ICMS></imposto></det>
<total><ICMSTot><vProd>24000.00</vProd><vNF>24000.00</vNF></ICMSTot></total>
<cobr><dup><nDup>001</nDup><dVenc>${dayInBrasilia(30)}</dVenc><vDup>24000.00</vDup></dup></cobr>
</infNFe></NFe></nfeProc>`;
  return { name: "nota-4821.xml", mimeType: "text/xml", buffer: Buffer.from(xml) };
}

async function imported(page: Page, world: World, issuer: string): Promise<string> {
  const companies = await api<{ id: string; document: string }[]>(world, "get", "/companies");
  const own = companies.find((company) => company.id === world.companyId)?.document.replace(/\D/g, "") ?? "";
  await open(page, "/fiscal/importar");
  await page.locator('input[type="file"]').setInputFiles([note(issuer, own)]);
  await expect(page).toHaveURL(/\/fiscal\/importar\/[0-9a-f-]{36}$/, { timeout: 60_000 });
  await page.getByRole("checkbox", { name: /Manter esta nota marcada como/ }).check({ timeout: 60_000 });
  await page.getByRole("button", { name: "Importar 1 nota", exact: true }).click();
  await page
    .getByRole("dialog", { name: "Importar 1 nota?" })
    .getByRole("button", { name: "Importar 1 nota", exact: true })
    .click();
  await expect(page.getByRole("heading", { name: /Importação concluída/ })).toBeVisible({ timeout: 60_000 });
  const [invoice] = await api<Invoice[]>(world, "get", "/invoices?per_page=100");
  return invoice.id;
}

async function filledForm(page: Page, quantity: string): Promise<void> {
  await expect(page.getByText(/^Preenchido pela nota 4821/)).toBeVisible({ timeout: 30_000 });
  await expect(page.getByRole("combobox", { name: "Produtor" })).toContainText("Produtor E2E");
  await expect(page.getByRole("combobox", { name: "Produto", exact: true })).toContainText("Soja E2E");
  await expect(page.getByRole("textbox", { name: "Quantidade", exact: true })).toHaveValue(quantity);
  await expect(page.getByRole("textbox", { name: "Preço por saca" })).toHaveValue("120,00");
  await expect(page.getByText("Sim, a nota já está aqui · Nota 4821")).toBeVisible();
}

const offer = (page: Page) => page.getByRole("link", { name: OPEN_PURCHASE }).filter({ visible: true });

test("registers one purchase from a received note, frees it by the undo and fills it again with the ticket", async ({
  page,
  browser,
}) => {
  test.setTimeout(480_000);
  const world = await newWorld(page, "notacompra");
  const soy = await grain(world);
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  const document = randomCpf();
  const producer = await api<{ id: string }>(world, "post", "/partners", {
    name: "Produtor E2E",
    document,
    phone: `+55${randomMobile()}`,
    types: ["producer"],
  });
  await api(world, "patch", `/product-taxes/${soy.productId}`, { ncm: "12019000", unit: "KG" });
  await api(world, "post", "/movements", {
    kind: "entry",
    lines: [{ ...line, owner_id: producer.id, quantity: sacks(200) }],
  });
  await api(world, "post", "/board-prices", { product_id: soy.productId, price_per_sack: 11_000 });
  const purchases = () => api<Purchase[]>(world, "get", "/purchases?per_page=100");
  const bills = async () => (await api<unknown[]>(world, "get", "/titles?kind=payable&per_page=100")).length;

  const invoiceId = await imported(page, world, document.replace(/\D/g, ""));
  const notePage = `/fiscal/notas/${invoiceId}`;
  const invoice = () => api<Invoice>(world, "get", `/invoices/${invoiceId}`);

  const stale = await page.context().newPage();
  await open(stale, notePage);
  await stale.getByRole("button", { name: OPEN_BILL }).filter({ visible: true }).first().click();
  const billDialog = stale.getByRole("dialog", { name: OPEN_BILL });
  await billDialog.getByRole("combobox", { name: /^Categoria/ }).click();
  await stale.getByRole("option", { name: /Energia/ }).click();

  await page.bringToFront();
  await open(page, notePage);
  await offer(page).first().click();
  await expect(page).toHaveURL(new RegExp(`/comercial/compras/nova\\?nota=${invoiceId}`));
  await atBothWidths(page, "nc-01-compra-preenchida", () => filledForm(page, "200,00"));
  await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
  await expect.poll(async () => (await purchases()).length, { timeout: 30_000 }).toBe(1);
  const [{ id: purchaseId }] = await purchases();
  const purchase = () => api<Purchase>(world, "get", `/purchases/${purchaseId}`);
  await expect.poll(async () => (await invoice()).operation_id, { timeout: 30_000 }).toBe(purchaseId);
  await expect.poll(async () => (await purchase()).stock_movement_id, { timeout: 30_000 }).not.toBeNull();
  await expect.poll(async () => (await purchase()).title_id, { timeout: 30_000 }).not.toBeNull();
  expect(await purchase()).toMatchObject({
    quantity: sacks(200),
    producer_note: "with_note",
    fiscal_note: { invoice_id: invoiceId, number: "4821" },
  });

  await stale.bringToFront();
  await billDialog.getByRole("button", { name: "Criar conta a pagar", exact: true }).click();
  await expect(billDialog).toContainText(/já gera a conta|já tem uma compra/);
  await checkAccessible(stale);
  await picture(stale, "nc-02-conta-recusada");
  await stale.close();
  await page.bringToFront();
  expect(await bills()).toBe(1);

  await open(page, `/comercial/compras/${purchaseId}`);
  await atBothWidths(page, "nc-03-compra-com-a-nota", async () => {
    await expect(
      page.getByRole("button", { name: "Ações da nota 4821" }).filter({ visible: true }).first(),
    ).toBeVisible();
  });

  await open(page, notePage);
  await atBothWidths(page, "nc-04-nota-com-a-compra", async () => {
    await expect(
      page.getByRole("main").getByRole("link", { name: "Ver a compra" }).filter({ visible: true }).first(),
    ).toHaveAttribute("href", `/comercial/compras/${purchaseId}`);
    await expect(offer(page)).toHaveCount(0);
    await expect(page.getByRole("button", { name: OPEN_BILL })).toHaveCount(0);
  });

  await open(page, `/comercial/compras/nova?nota=${invoiceId}`);
  await atBothWidths(page, "nc-05-segunda-compra-recusada", async () => {
    await expect(page.getByRole("status").filter({ hasText: HAS_PURCHASE })).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver a compra" })).toHaveAttribute(
      "href",
      `/comercial/compras/${purchaseId}`,
    );
    await expect(page.getByRole("textbox", { name: "Quantidade", exact: true })).toHaveCount(0);
  });
  expect(await purchases()).toHaveLength(1);

  const clerk = await newMember(browser, world, [
    "purchase:create",
    "invoice:read",
    "partner:read",
    "product:read",
    "harvest:read",
  ]);

  await open(page, `/comercial/compras/${purchaseId}`);
  await page.getByRole("button", { name: "Mais ações" }).click();
  await page.getByRole("menuitem", { name: "Estornar compra" }).click();
  const reversal = page.getByRole("alertdialog", { name: "Estornar a compra de Soja E2E?" });
  await expect(reversal).toContainText("A nota ligada a esta compra, se houver, pode ser usada de novo");
  await checkAccessible(page);
  await reversal.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada por engano");
  await reversal.getByRole("button", { name: "Estornar", exact: true }).click();
  await expect(page.getByText("Compra estornada.")).toBeVisible();
  await expect.poll(async () => (await purchase()).status, { timeout: 30_000 }).toBe("canceled");

  await open(clerk.page, notePage);
  await atBothWidths(clerk.page, "nc-06-quem-nao-ve-compras", async () => {
    await expect(offer(clerk.page).first()).toBeVisible();
    await expect(clerk.page.getByRole("link", { name: "Ver a compra" })).toHaveCount(0);
  });
  await offer(clerk.page).first().click();
  await filledForm(clerk.page, "200,00");
  await checkAccessible(clerk.page);
  await clerk.page.context().close();

  await open(page, notePage);
  await atBothWidths(page, "nc-07-nota-livre", async () => {
    await expect(offer(page).first()).toBeVisible();
  });

  const { id: ticketId } = await api<{ id: string }>(world, "post", "/manual-tickets", {
    direction: "inbound",
    product_id: soy.productId,
    harvest_id: soy.harvestId,
    partners: { producer: producer.id },
    gross_weight_kg: 22_600,
    tare_weight_kg: 10_000,
    second_weighing_at: new Date(Date.now() - 60_000).toISOString(),
    tractor_plate: "ABC1D23",
  });
  const ticket = () => api<Ticket>(world, "get", `/tickets/${ticketId}`);
  const { manual } = await ticket();
  if (manual?.approval?.status === "waiting") {
    await api(world, "post", `/manual-tickets/${ticketId}/approve`, { version: manual.approval.version }, 200);
  }
  await expect.poll(async () => (await ticket()).stock_status, { timeout: 30_000 }).toBe("posted");
  const { scale_code: code } = await ticket();
  await api(world, "put", `/invoices/${invoiceId}/ticket`, { ticket_id: ticketId });

  await open(page, `/comercial/compras/nova?nota=${invoiceId}`);
  await atBothWidths(page, "nc-08-preenchida-pelo-ticket", async () => {
    await filledForm(page, "210,00");
    await expect(page.getByText(`Peso final do ticket ${code}: 12.600 kg, 600 kg a mais.`)).toBeVisible();
  });

  const ticketRead = `**/tickets/${ticketId}`;
  await page.route(ticketRead, (route) =>
    route.request().resourceType() === "document" ? route.continue() : route.abort(),
  );
  await open(page, `/comercial/compras/nova?nota=${invoiceId}`);
  const retry = page.getByRole("button", { name: "Tentar de novo" });
  await expect(retry).toBeVisible({ timeout: 30_000 });
  const quantity = page.getByRole("textbox", { name: "Quantidade", exact: true });
  await quantity.fill("10");
  await quantity.blur();
  await page.unroute(ticketRead);
  await retry.click();
  await atBothWidths(page, "nc-09-digitado-fica", async () => {
    await expect(page.getByText(new RegExp(`Peso final do ticket ${code}: 12\\.600\\skg`))).toBeVisible();
    await expect(quantity).toHaveValue("10");
  });
  expect(await purchases()).toHaveLength(1);
});
