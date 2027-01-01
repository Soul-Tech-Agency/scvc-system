import { expect, type Page, test } from "@playwright/test";

import { randomMobile } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { BACKEND_LOG } from "./support/real-backend";
import { api, checkAccessible, dayInBrasilia, newWorld, picture, type World } from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const SUPPLIER_CNPJ = "11222333000181";
const OFFER = "Registrar compra de insumos a partir da nota";
const SUBMIT = "Registrar compra de insumos";
const HAS_PURCHASE = "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra.";
const TRIPS_TITLE = "Parte desta venda já está em uma compra";

type Invoice = { id: string; number: string; operation: string | null; operation_id: string | null };
type Purchase = { id: string; status: string; total: number; title_id: string | null };
type Item = { product: "fertilizer" | "diesel"; description: string; unit: string; quantity: string; price: string; total: string };

const FERTILIZER: Item = { product: "fertilizer", description: "FERTILIZANTE 04-14-08", unit: "TON", quantity: "10.0000", price: "2500.0000000000", total: "25000.00" };
const DIESEL: Item = { product: "diesel", description: "OLEO DIESEL S10", unit: "L", quantity: "1000.0000", price: "6.0000000000", total: "6000.00" };
const NCM = { fertilizer: "31052000", diesel: "27101921" };

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function atBothWidths(page: Page, name: string, check: () => Promise<void>): Promise<void> {
  for (const [width, height] of [[390, 844], [1280, 720]] as const) {
    await page.setViewportSize({ width, height });
    await check();
    await checkAccessible(page);
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
    ).toBeLessThanOrEqual(1);
    await picture(page, `${name}-${width}`);
  }
}

function accessKey(day: string, number: number): string {
  const serial = String(number).padStart(9, "0");
  const body = `41${day.slice(2, 4)}${day.slice(5, 7)}${SUPPLIER_CNPJ}55001${serial}1${serial.slice(1)}`;
  const sum = [...body].reverse().reduce((total, digit, index) => total + Number(digit) * ((index % 8) + 2), 0);
  return `${body}${11 - (sum % 11) >= 10 ? 0 : 11 - (sum % 11)}`;
}

type Note = { day: string; number: number; cfop: string; items: Item[]; total: string; freight?: string; names?: number; parcels?: [string, string][] };

function note(recipient: string, { day, number, cfop, items, total, freight, names, parcels }: Note) {
  const key = accessKey(day, number);
  const tag = recipient.length === 11 ? "CPF" : "CNPJ";
  const named = names ? `<NFref><refNFe>${accessKey(day, names)}</refNFe></NFref>` : "";
  const lines = items
    .map(
      (item, index) =>
        `<det nItem="${index + 1}"><prod><cProd>${item.product}</cProd><xProd>${item.description}</xProd><NCM>${NCM[item.product]}</NCM><CFOP>${cfop}</CFOP><uCom>${item.unit}</uCom><qCom>${item.quantity}</qCom><vUnCom>${item.price}</vUnCom><vProd>${item.total}</vProd></prod><imposto><ICMS><ICMS40><orig>0</orig><CST>41</CST></ICMS40></ICMS></imposto></det>`,
    )
    .join("");
  const bill = parcels
    ? `<cobr>${parcels.map(([due, value], index) => `<dup><nDup>00${index + 1}</nDup><dVenc>${due}</dVenc><vDup>${value}</vDup></dup>`).join("")}</cobr>`
    : "";
  const freightTag = freight ? `<vFrete>${freight}</vFrete>` : "";
  const xml = `<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><NFe><infNFe Id="NFe${key}" versao="4.00">
<ide><cUF>41</cUF><mod>55</mod><serie>1</serie><nNF>${number}</nNF><dhEmi>${day}T00:00:01-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb><finNFe>1</finNFe>${named}</ide>
<emit><CNPJ>${SUPPLIER_CNPJ}</CNPJ><xNome>Fornecedor Exemplo</xNome><enderEmit><xLgr>Rua A</xLgr><nro>10</nro><xBairro>Centro</xBairro><cMun>4106902</cMun><xMun>Curitiba</xMun><UF>PR</UF><CEP>80000000</CEP></enderEmit><IE>9087654321</IE></emit>
<dest><${tag}>${recipient}</${tag}><xNome>Cerealista Exemplo</xNome></dest>
${lines}
<total><ICMSTot><vProd>${total}</vProd>${freightTag}<vNF>${total}</vNF></ICMSTot></total>${bill}
</infNFe></NFe></nfeProc>`;
  return { name: `nota-${number}.xml`, mimeType: "text/xml", buffer: Buffer.from(xml) };
}

const invoices = (world: World) => api<Invoice[]>(world, "get", "/invoices?per_page=100");
const purchases = (world: World) => api<Purchase[]>(world, "get", "/input-purchases?per_page=100");
const bills = (world: World) => api<{ id: string }[]>(world, "get", "/titles?kind=payable&per_page=100");
const movements = (world: World) => api<unknown[]>(world, "get", "/movements?per_page=100");

async function setUp(page: Page, label: string) {
  const world = await newWorld(page, label);
  const companies = await api<{ id: string; document: string }[]>(world, "get", "/companies");
  const own = companies.find((company) => company.id === world.companyId)?.document.replace(/\D/g, "") ?? "";
  await api(world, "post", "/partners", {
    name: "Fornecedor Exemplo",
    document: SUPPLIER_CNPJ,
    phone: `+55${randomMobile()}`,
    types: ["supplier"],
  });
  await api(world, "post", "/categories", { name: "Insumos Exemplo", kind: "expense" });
  const product = async (body: Record<string, string>, ncm: string, unit: string) => {
    const { id } = await api<{ id: string }>(world, "post", "/products", body);
    await api(world, "patch", `/product-taxes/${id}`, { ncm, unit });
    return id;
  };
  const fertilizer = await product({ name: "Adubo Exemplo", category: "other", unit: "kilogram" }, NCM.fertilizer, "KG");
  const diesel = await product({ name: "Diesel Exemplo", category: "fuel", subcategory: "diesel_s10", unit: "liter" }, NCM.diesel, "L");
  const stock = async () => {
    const rows = await api<{ product_id: string; quantity: number }[]>(world, "get", "/stock-balances?per_page=100");
    const of = (id: string) => rows.filter((row) => row.product_id === id).reduce((sum, row) => sum + row.quantity, 0);
    return [of(fertilizer), of(diesel)];
  };
  return { world, own, stock };
}

async function imported(page: Page, world: World, file: ReturnType<typeof note>, number: number): Promise<string> {
  await open(page, "/fiscal/importar");
  await page.locator('input[type="file"]').setInputFiles([file]);
  await expect(page).toHaveURL(/\/fiscal\/importar\/[0-9a-f-]{36}$/, { timeout: 60_000 });
  await page.getByRole("checkbox", { name: /Manter esta nota marcada como/ }).check({ timeout: 60_000 });
  await page.getByRole("button", { name: "Importar 1 nota", exact: true }).click();
  await page
    .getByRole("dialog", { name: "Importar 1 nota?" })
    .getByRole("button", { name: "Importar 1 nota", exact: true })
    .click();
  await expect(page.getByRole("heading", { name: /Importação concluída/ })).toBeVisible({ timeout: 60_000 });
  const found = (await invoices(world)).find((invoice) => invoice.number === String(number));
  expect(found, `note ${number}`).toBeDefined();
  return found!.id;
}

const offer = (page: Page) => page.getByRole("link", { name: OFFER }).filter({ visible: true });
const box = (page: Page, name: string) => page.getByRole("textbox", { name, exact: true });
const picker = (page: Page, name: string) => page.getByRole("combobox", { name, exact: true });

async function chooseCategory(page: Page): Promise<void> {
  await picker(page, "Categoria").click();
  await page.getByRole("option", { name: /Insumos Exemplo/ }).click();
  await expect(picker(page, "Categoria")).toContainText("Insumos Exemplo");
}

async function registered(page: Page): Promise<string> {
  await expect(page).toHaveURL(/\/financeiro\/compras-de-insumos\/[0-9a-f-]{36}$/, { timeout: 30_000 });
  await expect(page.getByText("Compra de insumos registrada.", { exact: true }).first()).toBeVisible();
  return new URL(page.url()).pathname.split("/").at(-1) ?? "";
}

test("buys the two inputs of a received note once, and frees the note when the purchase is undone", async ({ page }) => {
  test.setTimeout(420_000);
  const { world, own, stock } = await setUp(page, "insumonota");
  const day = dayInBrasilia();
  const dues = [dayInBrasilia(30), dayInBrasilia(60)];
  const brazilian = (date: string) => date.split("-").reverse().join("/");
  const id = await imported(
    page,
    world,
    note(own, {
      day,
      number: 5120,
      cfop: "5102",
      items: [FERTILIZER, DIESEL],
      total: "31500.00",
      freight: "500.00",
      parcels: [[dues[0], "15750.00"], [dues[1], "15750.00"]],
    }),
    5120,
  );
  const notePage = `/fiscal/notas/${id}`;
  const formPage = `/financeiro/compras-de-insumos/nova?nota=${id}`;
  const invoice = async () => (await invoices(world)).find((each) => each.id === id);

  await open(page, notePage);
  await offer(page).first().click();
  await expect(page).toHaveURL(new RegExp(`/financeiro/compras-de-insumos/nova\\?nota=${id}`));
  const difference = page
    .getByText(/O total da nota é R\$\s31\.500,00: R\$\s500,00 a mais que esta compra\. Confira frete, desconto e impostos\./)
    .first();
  await atBothWidths(page, "in-01-compra-preenchida", async () => {
    await expect(page.getByText("Preenchido pela nota 5120. Confira antes de registrar: nada foi salvo ainda.")).toBeVisible();
    await expect(picker(page, "Fornecedor")).toContainText("Fornecedor Exemplo");
    await expect(box(page, "Data da compra")).toHaveValue(brazilian(day));
    await expect(picker(page, "Produto do item 1")).toContainText("Adubo Exemplo");
    await expect(picker(page, "Produto do item 2")).toContainText("Diesel Exemplo");
    await expect(box(page, "Quantidade do item 1")).toHaveValue("10000");
    await expect(box(page, "Quantidade do item 2")).toHaveValue("1000");
    await expect(box(page, "Custo total do item 1")).toHaveValue("25.000,00");
    await expect(box(page, "Custo total do item 2")).toHaveValue("6.000,00");
    await expect(box(page, "Vencimento da parcela 1")).toHaveValue(brazilian(dues[0]));
    await expect(box(page, "Vencimento da parcela 2")).toHaveValue(brazilian(dues[1]));
    await expect(box(page, "Valor da parcela 1")).toHaveValue("15.750,00");
    await expect(box(page, "Valor da parcela 2")).toHaveValue("15.750,00");
    await expect(page.getByText(/^Na nota: FERTILIZANTE 04-14-08, 10\sTON a R\$\s2\.500,00\.$/)).toBeVisible();
    await expect(difference).toBeVisible();
  });
  expect(await purchases(world)).toHaveLength(0);

  await page.getByRole("radio", { name: "Na mesma nota" }).check();
  await box(page, "Valor do frete").fill("500,00");
  await box(page, "Valor do frete").blur();
  await expect(difference).toHaveCount(0);
  await chooseCategory(page);
  await page.getByRole("button", { name: SUBMIT, exact: true }).click();
  const purchaseId = await registered(page);

  await expect.poll(stock, { timeout: 30_000 }).toEqual([10_000_000, 1_000_000]);
  await expect.poll(async () => (await invoice())?.operation_id, { timeout: 30_000 }).toBe(purchaseId);
  await expect.poll(async () => (await bills(world)).length, { timeout: 30_000 }).toBe(1);
  expect(await purchases(world)).toEqual([expect.objectContaining({ id: purchaseId, total: 3_150_000 })]);
  expect(await movements(world)).toHaveLength(2);

  await open(page, notePage);
  await expect(
    page.getByRole("main").getByRole("link", { name: "Compra de insumos", exact: true }).filter({ visible: true }).first(),
  ).toHaveAttribute("href", `/financeiro/compras-de-insumos/${purchaseId}`);
  await expect(offer(page)).toHaveCount(0);
  await picture(page, "in-02-nota-com-a-compra");

  await open(page, formPage);
  await expect(page.getByRole("status").filter({ hasText: HAS_PURCHASE })).toBeVisible();
  await expect(page.getByRole("link", { name: "Ver a compra" })).toHaveAttribute(
    "href",
    `/financeiro/compras-de-insumos/${purchaseId}`,
  );
  await expect(box(page, "Custo total do item 1")).toHaveCount(0);
  await checkAccessible(page);
  expect(await purchases(world)).toHaveLength(1);

  await open(page, `/financeiro/compras-de-insumos/${purchaseId}`);
  await page.getByRole("button", { name: "Estornar compra", exact: true }).click({ timeout: 60_000 });
  await page
    .getByRole("alertdialog", { name: "Estornar a compra de insumos?" })
    .getByRole("button", { name: "Estornar", exact: true })
    .click();
  await expect.poll(stock, { timeout: 30_000 }).toEqual([0, 0]);
  await expect.poll(async () => (await purchases(world))[0].status, { timeout: 30_000 }).toBe("canceled");

  await open(page, notePage);
  await expect(offer(page).first()).toBeVisible();
  await offer(page).first().click();
  await expect(box(page, "Custo total do item 1")).toHaveValue("25.000,00");
});

test("asks before buying the whole sale of a future delivery whose trip was already bought", async ({ page }) => {
  test.setTimeout(420_000);
  const { world, own, stock } = await setUp(page, "insumofuturo");
  const day = dayInBrasilia();
  const sale = await imported(
    page,
    world,
    note(own, { day, number: 1234, cfop: "5922", items: [{ ...DIESEL, quantity: "5000.0000", total: "30000.00" }], total: "30000.00" }),
    1234,
  );
  const trip = await imported(
    page,
    world,
    note(own, { day, number: 1301, cfop: "5117", items: [DIESEL], total: "6000.00", names: 1234 }),
    1301,
  );
  const fill = async (id: string, cost: string) => {
    await open(page, `/fiscal/notas/${id}`);
    await offer(page).first().click();
    await expect(picker(page, "Fornecedor")).toContainText("Fornecedor Exemplo");
    await expect(picker(page, "Produto do item 1")).toContainText("Diesel Exemplo");
    await expect(box(page, "Custo total do item 1")).toHaveValue(cost);
    await chooseCategory(page);
  };
  const submit = page.getByRole("button", { name: SUBMIT, exact: true });
  const written = async () => ({
    purchases: (await purchases(world)).length,
    bills: (await bills(world)).length,
    movements: (await movements(world)).length,
    stock: await stock(),
    link: (await invoices(world)).find((each) => each.id === sale)?.operation_id,
  });

  await fill(trip, "6.000,00");
  await submit.click();
  await registered(page);
  await expect.poll(stock, { timeout: 30_000 }).toEqual([0, 1_000_000]);
  await expect.poll(async () => (await bills(world)).length, { timeout: 30_000 }).toBe(1);
  const before = await written();

  await fill(sale, "30.000,00");
  await atBothWidths(page, "in-03-venda-inteira", async () => {
    await expect(
      page.getByText("A mercadoria desta nota vem depois, em outras notas. Registrada agora, ela entra inteira no estoque."),
    ).toBeVisible();
    await expect(page.getByText(/Esta é a nota da venda inteira, e parte dela já está em uma compra\./)).toBeVisible();
    await expect(page.getByRole("link", { name: /^Nota 1301: compra de insumos de / })).toBeVisible();
  });

  await submit.click();
  const question = page.getByRole("alertdialog", { name: TRIPS_TITLE });
  await atBothWidths(page, "in-04-pergunta", async () => {
    await expect(question).toContainText("Não ligue esta nota a uma compra de entrega");
    await expect(question.getByRole("button", { name: "Registrar mesmo assim" })).toBeVisible();
  });
  await question.getByRole("button", { name: "Voltar", exact: true }).click();
  await expect(question).toHaveCount(0);
  await expect(box(page, "Custo total do item 1")).toHaveValue("30.000,00");
  expect(await written()).toEqual(before);

  await submit.click();
  await question.getByRole("button", { name: "Registrar mesmo assim" }).click();
  const saleId = await registered(page);
  await expect.poll(written, { timeout: 30_000 }).toEqual({
    purchases: 2,
    bills: 2,
    movements: before.movements + 1,
    stock: [0, 6_000_000],
    link: saleId,
  });
});
