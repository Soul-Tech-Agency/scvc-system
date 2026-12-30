import { crc32 } from "node:zlib";

import { expect, test, type Page } from "@playwright/test";

import { randomCpf, randomMobile } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { BACKEND_LOG } from "./support/real-backend";
import {
  api,
  checkAccessible,
  monthsAgo,
  newMember,
  newPartner,
  newWorld,
  picture,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const XLSX_TYPE = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

function zip(files: Record<string, string>): Buffer {
  const locals: Buffer[] = [];
  const centrals: Buffer[] = [];
  let offset = 0;
  for (const [name, text] of Object.entries(files)) {
    const data = Buffer.from(text, "utf8");
    const path = Buffer.from(name, "utf8");
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt32LE(crc32(data), 14);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(path.length, 26);
    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4);
    central.writeUInt16LE(20, 6);
    local.copy(central, 16, 14, 26);
    central.writeUInt16LE(path.length, 28);
    central.writeUInt32LE(offset, 42);
    locals.push(local, path, data);
    centrals.push(central, path);
    offset += local.length + path.length + data.length;
  }
  const directory = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(Object.keys(files).length, 8);
  end.writeUInt16LE(Object.keys(files).length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, directory, end]);
}

function xlsx(rows: (string | number)[][]): Buffer {
  const cell = (value: string | number, column: number, row: number) => {
    const at = `${String.fromCharCode(65 + column)}${row + 1}`;
    return typeof value === "number"
      ? `<c r="${at}"><v>${value}</v></c>`
      : `<c r="${at}" t="inlineStr"><is><t>${value}</t></is></c>`;
  };
  const sheet = rows
    .map((values, row) => `<row r="${row + 1}">${values.map((value, column) => cell(value, column, row)).join("")}</row>`)
    .join("");
  const head = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>';
  const main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
  const office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
  const packaged = "http://schemas.openxmlformats.org/package/2006/relationships";
  const type = "application/vnd.openxmlformats-officedocument.spreadsheetml";
  return zip({
    "[Content_Types].xml": `${head}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="${type}.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="${type}.worksheet+xml"/></Types>`,
    "_rels/.rels": `${head}<Relationships xmlns="${packaged}"><Relationship Id="rId1" Type="${office}/officeDocument" Target="xl/workbook.xml"/></Relationships>`,
    "xl/workbook.xml": `${head}<workbook xmlns="${main}" xmlns:r="${office}"><sheets><sheet name="Folha" sheetId="1" r:id="rId1"/></sheets></workbook>`,
    "xl/_rels/workbook.xml.rels": `${head}<Relationships xmlns="${packaged}"><Relationship Id="rId1" Type="${office}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>`,
    "xl/worksheets/sheet1.xml": `${head}<worksheet xmlns="${main}"><sheetData>${sheet}</sheetData></worksheet>`,
  });
}

const COLUMNS = [
  "competencia",
  "tipo_folha",
  "cpf",
  "nome",
  "cargo",
  "salario_base",
  "horas_mes",
  "codigo_rubrica",
  "valor",
  "base_inss",
  "base_fgts",
  "valor_fgts",
  "base_irrf",
];

async function chooseFile(page: Page, name: string, buffer: Buffer): Promise<void> {
  await page.locator('input[type="file"]').setInputFiles({ name, mimeType: XLSX_TYPE, buffer });
  await page.getByRole("button", { name: "Continuar", exact: true }).click();
}

test("imports an xlsx payroll and shows the sector cost only to who may see it", async ({ page, browser }) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "folha");
  const competence = monthsAgo(1);
  const [year, month] = competence.split("-");
  const sector = await api<{ id: string }>(world, "post", "/payroll/cost-centers", {
    kind: "administrative",
    name: "Secador E2E",
  });
  await api(world, "post", "/payroll/rubrics", {
    code: "9001",
    description: "Salário E2E",
    nature: "earning",
    management_category: "salary",
    in_inss_base: true,
    in_fgts_base: true,
    in_irrf_base: true,
  });
  const category = await api<{ id: string }>(world, "post", "/categories", { name: "Salários E2E", kind: "expense" });
  const cpf = randomCpf();
  const partner = await api<{ id: string }>(world, "post", "/partners", {
    name: "Funcionária Inventada",
    document: cpf,
    phone: `+55${randomMobile()}`,
    types: ["employee"],
  });
  await api(world, "post", "/employees", {
    partner_id: partner.id,
    kind: "registered",
    job_title: "Operadora",
    admitted_on: `${monthsAgo(2)}-01`,
    salary: 300_000,
    salary_category_id: category.id,
    previous_month_paid: false,
    cost_center_id: sector.id,
  });
  const row = (rubric: string) => [
    `${month}/${year}`,
    "mensal",
    cpf,
    "Funcionária Inventada",
    "Operadora",
    3000,
    220,
    rubric,
    3000,
    3000,
    3000,
    240,
    3000,
  ];

  await page.goto("/folha/importar");
  await waitForHydration(page);
  await chooseFile(page, "folha-recusada.xlsx", xlsx([COLUMNS, row("7777")]));
  await expect(page.getByText("1 problema no arquivo. Nada foi importado. Corrija o arquivo e escolha-o de novo.")).toBeVisible();
  const problem = page.getByRole("table", { name: "Problemas do arquivo" }).getByRole("row").nth(1);
  await expect(problem).toContainText("codigo_rubrica");
  await expect(page.getByRole("button", { name: "Importar folha", exact: true })).toBeDisabled();
  await checkAccessible(page);
  await picture(page, "16-importacao-recusada");

  await page.getByRole("button", { name: "Trocar o arquivo" }).click();
  await chooseFile(page, "folha.xlsx", xlsx([COLUMNS, row("9001")]));
  await expect(page.getByText("O arquivo tem 1 funcionário.")).toBeVisible();
  await page.getByRole("textbox", { name: "Proventos" }).fill("3000,00");
  await page.getByRole("textbox", { name: "Descontos" }).fill("0,00");
  await page.getByRole("textbox", { name: "Líquido" }).fill("3000,00");
  await checkAccessible(page);
  await picture(page, "17-importacao-conferir");
  await page.getByRole("button", { name: "Importar folha", exact: true }).click();
  await expect(page.getByText(/^Folha de .+ importada\.$/)).toBeVisible();

  type Report = { name: string; amount: number | null };
  let amount = 0;
  await expect
    .poll(
      async () => {
        const rows = await api<Report[]>(world, "get", `/payroll/reports/cost-centers?competence=${competence}-01`);
        amount = rows.find((each) => each.name === "Secador E2E")?.amount ?? 0;
        return amount;
      },
      { timeout: 30_000 },
    )
    .toBeGreaterThanOrEqual(300_000);
  const costs = `/folha/relatorios/centros-de-custo?competencia=${competence}`;
  const money = new Intl.NumberFormat("pt-BR", { style: "currency", currency: "BRL" }).format(amount / 100);
  await page.goto(costs);
  await waitForHydration(page);
  const own = page.getByRole("row", { name: /Secador E2E/ });
  await expect(own).toContainText(money);
  await expect(own).toContainText("É o custo de uma pessoa só.");
  await checkAccessible(page);
  await picture(page, "18-custo-por-setor");

  const member = await newMember(browser, world, ["partner:read"]);
  await member.page.goto(costs);
  await expect(member.page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
  await expect(member.page.getByText("Secador E2E")).toHaveCount(0);
  await picture(member.page, "19-custo-por-setor-sem-permissao");

  await api(world, "patch", `/members/${member.memberId}`, { permissions: ["partner:read", "payroll_summary:read"] });
  await member.page.reload();
  const summary = member.page.getByRole("row", { name: /Secador E2E/ });
  await expect(summary).toContainText("Uma pessoa só");
  await expect(summary).not.toContainText(money);
  await checkAccessible(member.page);
  await picture(member.page, "20-custo-por-setor-so-totais");
  await member.page.context().close();
});

test("warns only an owner that a partner's payment account changed", async ({ page, browser }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "conta");
  const partner = await newPartner(world, "Fornecedor Inventado", "supplier");
  const account = await api<{ id: string }>(world, "post", `/partners/${partner.id}/payment-accounts`, {
    method: "pix",
    pix: { key_type: "email", key: "antes@example.com" },
  });
  await api(world, "patch", `/partners/${partner.id}/payment-accounts/${account.id}`, {
    pix: { key_type: "email", key: "depois@example.com" },
  });

  await page.goto("/");
  await waitForHydration(page);
  const bell = page.getByRole("banner").getByRole("button", { name: /^Avisos: \d+$/ });
  await expect(bell).toBeVisible({ timeout: 30_000 });
  await bell.click();
  const notices = page.getByRole("dialog", { name: "Avisos" });
  const notice = notices.getByRole("link", { name: /Conta de pagamento alterada: Fornecedor Inventado/ }).first();
  await expect(notice).toContainText(/Pix, .+ por você em .+ Confira antes de pagar\./);
  await checkAccessible(page);
  await picture(page, "21-aviso-conta-de-pagamento");
  await notice.click();
  await expect(page).toHaveURL(new RegExp(`/parceiros/${partner.id}/contas-para-pagamento$`));

  const member = await newMember(browser, world, ["partner:read"]);
  await member.page.goto("/");
  await waitForHydration(member.page);
  await member.page.getByRole("banner").getByRole("button", { name: /^Avisos/ }).click();
  const theirs = member.page.getByRole("dialog", { name: "Avisos" });
  await expect(theirs).toBeVisible();
  await expect(theirs.getByText(/Conta de pagamento alterada/)).toHaveCount(0);
  await member.page.context().close();
});
