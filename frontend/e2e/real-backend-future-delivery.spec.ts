import { expect, type Page, test } from "@playwright/test";

import { randomMobile } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG } from "./support/real-backend";
import { api, checkAccessible, dayInBrasilia, newWorld, picture, type World } from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";
const SUPPLIER_CNPJ = "11222333000181";
const OPEN_BILL = "Criar conta a pagar a partir das duplicatas";
const SUGGESTION = "Sugestão de vínculo";

type Invoice = { id: string; number: string; operation_id: string | null };

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function everywhere(page: Page, name: string): Promise<void> {
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    for (const [width, height] of [[390, 844], [1280, 720]] as const) {
      await page.setViewportSize({ width, height });
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      expect.soft(overflow, `${name} at ${width} px, ${colorScheme}`).toBeLessThanOrEqual(1);
      await picture(page, `r24-${name}-${width}-${colorScheme}`);
    }
    await checkAccessible(page);
  }
  await page.emulateMedia({ colorScheme: "light" });
}

function accessKey(model: "55" | "57", number: number): string {
  const day = dayInBrasilia(-1);
  const serial = String(number).padStart(9, "0");
  const body = `41${day.slice(2, 4)}${day.slice(5, 7)}${SUPPLIER_CNPJ}${model}001${serial}1${serial.slice(1)}`;
  const sum = [...body].reverse().reduce((total, digit, index) => total + Number(digit) * ((index % 8) + 2), 0);
  return `${body}${11 - (sum % 11) >= 10 ? 0 : 11 - (sum % 11)}`;
}

type Note = { number: number; cfop: string; total: string; names?: number; purpose?: 1 | 2; duplicata?: boolean };

function note(recipient: string, { number, cfop, total, names, purpose = 1, duplicata }: Note) {
  const key = accessKey("55", number);
  const tag = recipient.length === 11 ? "CPF" : "CNPJ";
  const named = names ? `<NFref><refNFe>${accessKey("55", names)}</refNFe></NFref>` : "";
  const bill = duplicata ? `<cobr><dup><nDup>001</nDup><dVenc>${dayInBrasilia(30)}</dVenc><vDup>${total}</vDup></dup></cobr>` : "";
  const xml = `<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><NFe><infNFe Id="NFe${key}" versao="4.00">
<ide><cUF>41</cUF><mod>55</mod><serie>1</serie><nNF>${number}</nNF><dhEmi>${dayInBrasilia(-1)}T10:30:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb><finNFe>${purpose}</finNFe>${named}</ide>
<emit><CNPJ>${SUPPLIER_CNPJ}</CNPJ><xNome>Fornecedor Exemplo</xNome><enderEmit><xLgr>Rua A</xLgr><nro>10</nro><xBairro>Centro</xBairro><cMun>4106902</cMun><xMun>Curitiba</xMun><UF>PR</UF><CEP>80000000</CEP></enderEmit><IE>9087654321</IE></emit>
<dest><${tag}>${recipient}</${tag}><xNome>Cerealista Exemplo</xNome></dest>
<det nItem="1"><prod><cProd>diesel</cProd><xProd>Diesel S10</xProd><NCM>27101921</NCM><CFOP>${cfop}</CFOP><uCom>L</uCom><qCom>1000.0000</qCom><vUnCom>1.0000000000</vUnCom><vProd>${total}</vProd></prod><imposto><ICMS><ICMS40><orig>0</orig><CST>41</CST></ICMS40></ICMS></imposto></det>
<total><ICMSTot><vProd>${total}</vProd><vNF>${total}</vNF></ICMSTot></total>${bill}
</infNFe></NFe></nfeProc>`;
  return { name: `nota-${number}.xml`, mimeType: "text/xml", buffer: Buffer.from(xml) };
}

async function ownDocument(world: World): Promise<string> {
  const companies = await api<{ id: string; document: string }[]>(world, "get", "/companies");
  return companies.find((company) => company.id === world.companyId)?.document.replace(/\D/g, "") ?? "";
}

const invoices = (world: World) => api<Invoice[]>(world, "get", "/invoices?per_page=100");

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

test("shows the sale for future delivery on a received note, offers its purchase and warns of a second one", async ({
  page,
}) => {
  test.setTimeout(420_000);
  const world = await newWorld(page, "entregafutura");
  const own = await ownDocument(world);
  const supplier = await api<{ id: string }>(world, "post", "/partners", {
    name: "Fornecedor Exemplo",
    document: SUPPLIER_CNPJ,
    phone: `+55${randomMobile()}`,
    types: ["supplier"],
  });
  const product = await api<{ id: string }>(world, "post", "/products", {
    name: "Diesel Exemplo",
    category: "fuel",
    subcategory: "diesel_s10",
    unit: "liter",
  });
  const category = await api<{ id: string }>(world, "post", "/categories", { name: "Insumos Exemplo", kind: "expense" });
  const purchaseOf = async (cents: number) =>
    (
      await api<{ id: string }>(world, "post", "/input-purchases", {
        supplier_id: supplier.id,
        purchased_on: dayInBrasilia(),
        category_id: category.id,
        items: [{ product_id: product.id, quantity: 1_000_000, cost: cents }],
        installments: [{ due_on: dayInBrasilia(30), amount: cents }],
      })
    ).id;
  const link = (invoiceId: string, purchaseId: string) =>
    api(world, "patch", `/invoices/${invoiceId}`, {
      operation: "input_purchase",
      operation_id: purchaseId,
      expected_operation_id: null,
    });
  const main = page.getByRole("main");
  const seen = (text: string) => main.getByText(text).filter({ visible: true });
  const delivery = main.getByRole("link", { name: "nota 1234", exact: true }).filter({ visible: true });
  const suggestion = main.getByText(SUGGESTION, { exact: true }).filter({ visible: true });
  const trip = (number: number) => note(own, { number, cfop: "5117", total: "10000.00", names: 1234 });

  const whole = await imported(page, world, note(own, { number: 1234, cfop: "5922", total: "50000.00" }), 1234);
  const first = await purchaseOf(5_000_000);
  await link(whole, first);
  const one = await imported(page, world, trip(1301), 1301);
  const two = await imported(page, world, trip(1302), 1302);
  const second = await purchaseOf(700_000);
  await link(two, second);

  await open(page, `/fiscal/notas/${whole}`);
  await expect(seen("Venda para entrega futura: a mercadoria vem em outras notas.")).toBeVisible();
  await everywhere(page, "nota-do-valor-total");

  await open(page, `/fiscal/notas/${one}`);
  await expect(delivery).toHaveAttribute("href", `/fiscal/notas/${whole}`);
  await expect(seen("Entrega da nota 1234").first()).toBeVisible();
  await expect(suggestion).toBeVisible();
  await expect(
    seen("A nota 1234, desta mesma venda, já está em uma compra. Vincule esta nota à mesma compra."),
  ).toBeVisible();
  await everywhere(page, "entrega-com-sugestao");
  await main.getByRole("button", { name: "Vincular", exact: true }).click();
  await expect(page.getByText("Nota vinculada.", { exact: true }).first()).toBeVisible();
  await expect(main.getByRole("link", { name: "Compra de insumos", exact: true }).filter({ visible: true }).first()).toHaveAttribute(
    "href",
    `/financeiro/compras-de-insumos/${first}`,
  );
  await expect(suggestion).toHaveCount(0);
  expect((await invoices(world)).find((invoice) => invoice.id === one)?.operation_id).toBe(first);

  await open(page, `/fiscal/notas/${two}`);
  await expect(
    seen("A nota 1234, desta mesma venda, está em outra compra de insumos. Confira se a compra não foi registrada duas vezes."),
  ).toBeVisible();
  await everywhere(page, "entrega-em-outra-compra");

  await open(page, `/financeiro/compras-de-insumos/${first}`);
  await page.getByRole("button", { name: "Estornar compra", exact: true }).click({ timeout: 60_000 });
  await page
    .getByRole("alertdialog", { name: "Estornar a compra de insumos?" })
    .getByRole("button", { name: "Estornar", exact: true })
    .click();
  await expect
    .poll(async () => (await api<{ status: string }>(world, "get", `/input-purchases/${first}`)).status, { timeout: 30_000 })
    .not.toBe("registered");
  const three = await imported(page, world, trip(1303), 1303);
  await open(page, `/fiscal/notas/${three}`);
  await expect(delivery).toBeVisible();
  await expect(suggestion).toHaveCount(0);
  await everywhere(page, "entrega-com-compra-estornada");

  const extra = await imported(
    page,
    world,
    note(own, { number: 1304, cfop: "5117", total: "2000.00", names: 1234, purpose: 2, duplicata: true }),
    1304,
  );
  const answered = page.waitForResponse((response) => response.url().endsWith(`/invoices/${extra}/future-delivery`));
  await open(page, `/fiscal/notas/${extra}`);
  await answered;
  await expect(page.getByRole("button", { name: OPEN_BILL }).filter({ visible: true }).first()).toBeVisible();
  await expect(delivery).toHaveCount(0);
  await expect(suggestion).toHaveCount(0);
  await everywhere(page, "complementar");
});

test("brings a removed CT-e back by attaching its own XML again", async ({ page }) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "cterestaurado");
  const key = accessKey("57", 77);
  const cte = {
    name: "cte-77.xml",
    mimeType: "text/xml",
    buffer: Buffer.from(`<?xml version="1.0" encoding="UTF-8"?>
<cteProc xmlns="http://www.portalfiscal.inf.br/cte"><CTe><infCte Id="CTe${key}">
<ide><mod>57</mod><serie>1</serie><nCT>77</nCT><dhEmi>${dayInBrasilia(-1)}T08:00:00-03:00</dhEmi><tpAmb>1</tpAmb></ide>
<emit><CNPJ>${SUPPLIER_CNPJ}</CNPJ><xNome>Transportadora Exemplo</xNome></emit>
<vPrest><vTPrest>1500.00</vTPrest></vPrest></infCte></CTe></cteProc>`),
  };
  const attached = await world.request.post(`${API_URL}/invoices`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
    multipart: { xml: cte },
  });
  expect(attached.status(), await attached.text()).toBe(201);
  const { id } = ((await attached.json()) as { data: { id: string } }).data;
  const kept = async () => (await invoices(world)).map((invoice) => invoice.id);

  await open(page, `/fiscal/notas/${id}`);
  await page.getByRole("button", { name: "Remover nota", exact: true }).filter({ visible: true }).first().click();
  const dialog = page.getByRole("alertdialog", { name: "Remover a nota 77?" });
  await expect(dialog).toContainText("anexar a nota de novo a traz de volta");
  await expect(dialog).not.toContainText("importar");
  await dialog.getByRole("button", { name: "Remover", exact: true }).click();
  await expect.poll(kept).toEqual([]);

  await open(page, "/fiscal/notas/anexar");
  await page.getByLabel("XML da nota (opcional)").setInputFiles(cte);
  const next = page.getByRole("button", { name: "Continuar", exact: true });
  const submit = page.getByRole("button", { name: "Anexar nota", exact: true });
  await expect(next.or(submit)).toBeVisible();
  while (!(await submit.isVisible())) {
    await next.click();
    await expect(next.or(submit)).toBeVisible();
  }
  await submit.click();
  await expect.poll(kept, { timeout: 30_000 }).toEqual([id]);
  await open(page, `/fiscal/notas/${id}`);
  await expect(page.getByRole("button", { name: "Remover nota", exact: true }).filter({ visible: true }).first()).toBeVisible();
  await everywhere(page, "cte-restaurado");
});
