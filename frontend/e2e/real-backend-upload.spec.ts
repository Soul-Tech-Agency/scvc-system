import { createHash, randomUUID } from "node:crypto";

import { expect, test, type APIRequestContext, type Locator, type Page } from "@playwright/test";

import type { UploadPurpose } from "@/lib/api/upload-paths";

import { randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG, logInViaApi, newPerson, registerViaApi } from "./support/real-backend";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";
const PART = 1_048_576;
const PURPOSES: UploadPurpose[] = [
  "finance_document",
  "finance_document_replace",
  "finance_contract_attachment",
  "finance_partner_contract_attachment",
  "finance_service_contract_attachment",
  "payroll_run_document",
];

type Session = { page: Page; request: APIRequestContext; companyId: string };
type Json = Record<string, unknown>;
type Seen = { opened: { status: number; id: string }[]; parts: { number: number; status: number }[]; targets: { path: string; status: number; body: string; file: boolean; name: string | undefined }[] };

const day = (offset: number) => new Date(Date.now() + offset * 86_400_000).toISOString().slice(0, 10);

function pdf(name: string, parts: number) {
  const buffer = Buffer.alloc(Math.floor((parts - 0.5) * PART), randomUUID());
  buffer.write("%PDF-1.4\n");
  return { name, mimeType: "application/pdf", buffer };
}

async function call(session: { request: APIRequestContext; companyId?: string }, method: "get" | "post" | "patch", path: string, data?: unknown) {
  const headers: Record<string, string> = { Origin: ORIGIN };
  if (session.companyId) headers["X-Company-Id"] = session.companyId;
  const response = await session.request[method](`${API_URL}${path}`, { headers, data });
  const text = await response.text();
  return { status: response.status(), text, data: (text ? (JSON.parse(text) as { data: Json }).data : {}) as Json };
}

async function created(session: { request: APIRequestContext; companyId?: string }, path: string, data: unknown): Promise<string> {
  let answer = await call(session, "post", path, data);
  for (let wait = 0; answer.status === 403 && wait < 20; wait += 1) {
    await new Promise((resolve) => setTimeout(resolve, 1_000));
    answer = await call(session, "post", path, data);
  }
  expect(answer.status, `${path}: ${answer.text}`).toBe(201);
  return answer.data.id as string;
}

async function owner(page: Page): Promise<Session> {
  const request = page.context().request;
  const person = await registerViaApi(request, newPerson("envio"));
  await logInViaApi(request, person, person.email, "sign_up");
  const companyId = await created({ request }, "/companies", { name: "Cerealista Envio E2E", document: randomCpf(), kind: "grain_merchant" });
  await page.context().addInitScript(
    ({ id, purposes }) => {
      window.localStorage.setItem("active_company_id", id);
      const has = Set.prototype.has;
      Set.prototype.has = function (this: Set<unknown>, value: unknown) {
        return (typeof value === "string" && purposes.includes(value)) || has.call(this, value);
      };
    },
    { id: companyId, purposes: PURPOSES as string[] },
  );
  return { page, request, companyId };
}

function watch(page: Page): Seen {
  const seen: Seen = { opened: [], parts: [], targets: [] };
  page.on("response", async (response) => {
    const request = response.request();
    const path = new URL(response.url()).pathname;
    if (!response.url().startsWith(API_URL)) return;
    const part = /^\/uploads\/[^/]+\/parts\/(\d+)$/.exec(path);
    if (request.method() === "PUT" && part) seen.parts.push({ number: Number(part[1]), status: response.status() });
    if (request.method() !== "POST") return;
    if (path === "/uploads") {
      const body = (await response.json()) as { data?: { id: string } };
      seen.opened.push({ status: response.status(), id: body.data?.id ?? "" });
    } else if (/\/(documents|attachments|replace|files)$/.test(path)) {
      const sent = request.postDataBuffer()?.toString("latin1") ?? "";
      seen.targets.push({ path, status: response.status(), body: await response.text(), file: sent.includes('name="file"') || !sent.includes('upload_id"'), name: /name="file_name"\r\n\r\n([^\r]*)/.exec(sent)?.[1] });
    }
  });
  return seen;
}

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function stored(session: Session, path: string): Promise<string> {
  const response = await session.request.get(`${API_URL}${path}`, { headers: { "X-Company-Id": session.companyId } });
  expect(response.status(), path).toBe(200);
  return createHash("sha256").update(await response.body()).digest("hex");
}

const digest = (file: { buffer: Buffer }) => createHash("sha256").update(file.buffer).digest("hex");

async function sentInParts(seen: Seen, parts: number, status: number): Promise<Json> {
  await expect.poll(() => seen.targets.length, { timeout: 60_000 }).toBeGreaterThan(0);
  expect(seen.opened.at(-1)?.status).toBe(201);
  expect(seen.parts.filter((one) => one.status === 200).map((one) => one.number).sort((a, b) => a - b)).toEqual(Array.from({ length: parts }, (_, index) => index + 1));
  expect(seen.targets).toHaveLength(1);
  expect(seen.targets[0].status, seen.targets[0].body).toBe(status);
  expect(seen.targets[0].file, "the route got the upload, not the file").toBe(false);
  return (JSON.parse(seen.targets[0].body) as { data: Json }).data;
}

async function records(session: Session) {
  const partner = (name: string) => created(session, "/partners", { name, document: randomCpf(), types: ["producer", "customer"] });
  const [first, second] = [await partner("Maria Lima"), await partner("Porto Teste")];
  const product = await created(session, "/products", { name: "Soja", category: "grain", subcategory: "soybean", unit: "kilogram" });
  const harvest = await created(session, "/harvests", { name: "Soja 2026", crop: "soybean", starts_on: day(-200), ends_on: day(100) });
  return { first, second, product, harvest };
}

async function chooseCopy(page: Page, file: ReturnType<typeof pdf>, button = "Adicionar vias", title = "Adicionar vias assinadas"): Promise<Locator> {
  await page.getByRole("button", { name: button }).first().click();
  const sheet = page.getByRole("dialog", { name: title });
  await sheet.locator("input[type=file]").last().setInputFiles(file);
  await sheet.getByRole("button", { name: "Enviar", exact: true }).click();
  return sheet;
}

async function purchase(session: Session): Promise<string> {
  const { first, product, harvest } = await records(session);
  return created(session, "/contracts", {
    kind: "purchase", partner_id: first, product_id: product, harvest_id: harvest, quantity: 6_000_000,
    delivery_from: day(-10), delivery_until: day(60), pricing: "fixed", price_per_sack: 6_000, payment_modality: "on_delivery",
  });
}

async function payable(session: Session): Promise<string> {
  const category = await created(session, "/categories", { name: "Energia E2E", kind: "expense" });
  const { first } = await records(session);
  const answer = await call(session, "post", "/titles", {
    kind: "payable", description: "Energia de teste", partner_id: first, category_id: category,
    installments: [{ due_on: day(10), amount: 10_000 }],
  });
  expect(answer.status, answer.text).toBe(201);
  return answer.data.id as string;
}

test.describe("#81 files sent in parts against the real API", () => {
  test.setTimeout(150_000);

  test("signed copy of a contract: cut by the network, resumed after a reload", async ({ page }) => {
    const session = await owner(page);
    const contract = await purchase(session);
    const seen = watch(page);
    await open(page, `/comercial/contratos/${contract}`);
    const file = pdf("contrato.pdf", 5);
    let cut = true;
    await page.route(`${API_URL}/uploads/*/parts/*`, async (route) => {
      const part = Number(new URL(route.request().url()).pathname.split("/").at(-1));
      if (cut && part > 2 && route.request().method() === "PUT") await route.abort("connectionreset");
      else await route.continue();
    });
    const sheet = await chooseCopy(page, file);
    await expect(sheet.getByRole("button", { name: /Tentar de novo/ }).first()).toBeVisible({ timeout: 60_000 });
    const before = seen.parts.filter((one) => one.status === 200).map((one) => one.number).sort();
    expect(before).toEqual([1, 2]);
    expect(seen.targets).toEqual([]);

    cut = false;
    await page.reload();
    await waitForHydration(page);
    const [first] = seen.opened;
    await chooseCopy(page, file);
    await expect.poll(() => seen.targets.length, { timeout: 60_000 }).toBe(1);

    expect(seen.opened.at(-1)).toEqual({ status: 200, id: first.id });
    expect(seen.parts.filter((one) => one.status === 200).map((one) => one.number).sort()).toEqual([1, 2, 3, 4, 5]);
    expect(seen.targets[0].status, seen.targets[0].body).toBe(201);
    expect(seen.targets[0].file).toBe(false);
    const { data } = JSON.parse(seen.targets[0].body) as { data: Json };
    expect(data).toMatchObject({ size_bytes: file.buffer.length, original_name: "contrato.pdf" });
    expect(await stored(session, `/contracts/${contract}/attachments/${data.id as string}`)).toBe(digest(file));
  });

  test("a file of a task: cut by the network, resumed after a reload, then removed", async ({ page }) => {
    const session = await owner(page);
    const area = await created(session, "/areas", { name: "Pátio E2E" });
    const me = await call(session, "get", "/me");
    const task = await created(session, "/tasks", { title: "Trocar a correia", area_id: area, responsible_ids: [me.data.id] });
    const seen = watch(page);
    await open(page, `/tarefas/${task}`);
    const file = pdf("orcamento.pdf", 5);
    let cut = true;
    await page.route(`${API_URL}/uploads/*/parts/*`, async (route) => {
      const part = Number(new URL(route.request().url()).pathname.split("/").at(-1));
      if (cut && part > 2 && route.request().method() === "PUT") await route.abort("connectionreset");
      else await route.continue();
    });
    const files = page.getByRole("region", { name: "Arquivos" });
    await files.locator("input[type=file]").setInputFiles(file);
    await expect(files.getByRole("button", { name: /Tentar de novo/ }).first()).toBeVisible({ timeout: 60_000 });
    expect(seen.parts.filter((one) => one.status === 200).map((one) => one.number).sort()).toEqual([1, 2]);
    expect(seen.targets).toEqual([]);

    cut = false;
    await page.reload();
    await waitForHydration(page);
    const [first] = seen.opened;
    await files.locator("input[type=file]").setInputFiles(file);
    await expect.poll(() => seen.targets.length, { timeout: 60_000 }).toBe(1);
    expect(seen.opened.at(-1)).toEqual({ status: 200, id: first.id });
    expect(seen.parts.filter((one) => one.status === 200).map((one) => one.number).sort()).toEqual([1, 2, 3, 4, 5]);
    expect(seen.targets[0].status, seen.targets[0].body).toBe(201);
    expect(seen.targets[0].file, "the route got the upload, not the file").toBe(false);
    const { data } = JSON.parse(seen.targets[0].body) as { data: Json };
    expect(data).toMatchObject({ kind: "pdf", name: "orcamento.pdf", size_bytes: file.buffer.length });
    const address = `/tasks/${task}/files/${data.id as string}`;
    expect(await stored(session, address)).toBe(digest(file));

    await files.getByRole("button", { name: "Ações do arquivo orcamento.pdf" }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    const question = page.getByRole("alertdialog", { name: "Remover o arquivo “orcamento.pdf”?" });
    const gone = page.waitForResponse((response) => response.request().method() === "DELETE" && response.url().endsWith(address));
    await question.getByRole("button", { name: "Remover" }).click();
    expect((await gone).status()).toBe(204);
    await expect(files.getByText("orcamento.pdf")).toHaveCount(0);
    expect((await call(session, "get", address)).status).toBe(404);
  });

  test("signed copies of a partner contract and of a service contract", async ({ page }) => {
    const session = await owner(page);
    const { first, second, product, harvest } = await records(session);
    const settings = await call(session, "patch", "/finance/settings", { shareholder_ids: [first] });
    expect(settings.status, settings.text).toBe(200);
    const partner = await created(session, "/partner-contracts", {
      seller_id: first, buyer_id: second, product_id: product, harvest_id: harvest, quantity: 60_000_000,
      price_per_sack: 13_000, delivery_from: day(-10), delivery_until: day(60),
    });
    const service = await created(session, "/service-contracts", {
      partner_id: second, product_id: product, harvest_id: harvest, payment_modality: "term", payment_term_days: 30,
      delivery_from: day(-10), delivery_until: day(60), lines: [{ service_type: "cleaning", pricing: "per_sack", price: 150 }],
    });
    const copies = [
      {
        path: `/comercial/contratos-de-socios/${partner}`,
        api: `/partner-contracts/${partner}/attachments`,
        button: "Adicionar notas",
        title: "Adicionar notas do sócio",
        name: "arquivo",
        record: { size_bytes: 1.5 * PART },
      },
      {
        path: `/comercial/contratos/servico/${service}`,
        api: `/service-contracts/${service}/attachments`,
        button: "Adicionar vias",
        title: "Adicionar vias assinadas",
        name: "via.pdf",
        record: { size_bytes: 1.5 * PART, original_name: "via.pdf" },
      },
    ];
    for (const { path, api, button, title, name, record } of copies) {
      await open(page, path);
      page.removeAllListeners("response");
      const seen = watch(page);
      const file = pdf("via.pdf", 2);
      await chooseCopy(page, file, button, title);
      const data = await sentInParts(seen, 2, 201);
      expect(data).toMatchObject(record);
      expect(seen.targets[0].name).toBe(name);
      expect(await stored(session, `${api}/${data.id as string}`)).toBe(digest(file));
    }
  });

  test("a document of a conta, then its replacement", async ({ page }) => {
    const session = await owner(page);
    const title = await payable(session);
    await open(page, `/financeiro/contas-a-pagar/${title}`);
    let seen = watch(page);
    const file = pdf("boleto.pdf", 3);
    await page.getByRole("button", { name: "Anexar documento" }).first().click();
    const dialog = page.getByRole("dialog", { name: /Anexar documento a/ });
    await dialog.locator("input[type=file]").setInputFiles(file);
    await dialog.getByRole("combobox", { name: /Tipo do documento/ }).click();
    await page.getByRole("option", { name: "Outro" }).click();
    await dialog.getByRole("button", { name: "Anexar", exact: true }).click();
    await expect(page.getByText("Documento anexado.").first()).toBeVisible({ timeout: 60_000 });
    const document = await sentInParts(seen, 3, 201);
    expect(document.current_version).toMatchObject({ number: 1, sha256: digest(file), size_bytes: file.buffer.length });

    page.removeAllListeners("response");
    seen = watch(page);
    const next = pdf("boleto-novo.pdf", 2);
    await page.getByRole("button", { name: /^Ações/ }).last().click();
    await page.getByRole("menuitem", { name: "Substituir arquivo" }).click();
    const replacing = page.getByRole("dialog", { name: "Substituir arquivo" });
    await replacing.locator("input[type=file]").setInputFiles(next);
    await replacing.getByRole("button", { name: "Substituir", exact: true }).click();
    await expect.poll(() => seen.targets.length, { timeout: 60_000 }).toBe(1);
    const replaced = await sentInParts(seen, 2, 200);
    expect(replaced.id).toBe(document.id);
    expect(replaced.current_version).toMatchObject({ number: 2, sha256: digest(next) });
  });

  test("the accountant's report, and the same report again with the first one's date", async ({ page }) => {
    const session = await owner(page);
    const competence = `${day(-40).slice(0, 7)}-01`;
    const partner = await created(session, "/partners", { name: "Pedro Teste", document: randomCpf(), types: ["employee"] });
    const category = await created(session, "/categories", { name: "Salários E2E", kind: "expense" });
    const employee = await created(session, "/employees", {
      partner_id: partner, kind: "registered", job_title: "Tratorista", admitted_on: "2020-01-06", salary: 300_000, salary_category_id: category, previous_month_paid: false,
    });
    const rubric = await created(session, "/payroll/rubrics", {
      code: "E2E1", description: "Salário E2E", nature: "earning", in_inss_base: true, in_fgts_base: true, in_irrf_base: true,
      management_category: "other", in_provision_average: false,
    });
    const id = await created(session, "/payroll/runs", {
      competence, run_type: "monthly", reported: { earnings: 300_000, deductions: 0, net: 300_000 },
      employees: [{
        employee_id: employee, job_title: "Tratorista", base_salary: 300_000, monthly_hours: 22_000, inss_base: 300_000, fgts_base: 300_000,
        fgts_amount: 24_000, irrf_base: 300_000, lines: [{ rubric_id: rubric, reference: null, amount: 300_000 }],
      }],
    });
    const late = await page.context().newPage();
    await open(page, `/folha/${id}`);
    await open(late, `/folha/${id}`);
    await expect(late.locator("#run-pdf-file")).toBeAttached();
    const file = pdf("folha.pdf", 2);
    const send = async (tab: Page) => {
      await tab.locator("#run-pdf-file").setInputFiles(file);
      await tab.getByRole("button", { name: "Anexar PDF" }).click();
    };
    let seen = watch(page);
    await send(page);
    await expect(page.getByText("PDF do contador anexado.", { exact: true }).first()).toBeVisible({ timeout: 60_000 });
    const first = await sentInParts(seen, 2, 201);
    expect(first).toMatchObject({ document_id: expect.any(String), size_bytes: file.buffer.length });
    expect(await stored(session, `/payroll/documents/${first.document_id as string}/file`)).toBe(digest(file));
    const [year, month, date] = (first.document_date as string).split("-");

    seen = watch(late);
    await send(late);
    await expect(late.getByText(`Este relatório já estava anexado, com data de ${date}/${month}/${year}.`).first()).toBeVisible({ timeout: 60_000 });
    const again = await sentInParts(seen, 2, 200);
    expect(again.document_id).toBe(first.document_id);
  });

  test("canceling a file with two parts stored asks first, discards the upload and records nothing", async ({ page }) => {
    const session = await owner(page);
    const contract = await purchase(session);
    await open(page, `/comercial/contratos/${contract}`);
    const seen = watch(page);
    await page.route(`${API_URL}/uploads/*/parts/*`, async (route) => {
      const part = Number(new URL(route.request().url()).pathname.split("/").at(-1));
      if (part > 2 && route.request().method() === "PUT") await route.abort("connectionreset");
      else await route.continue();
    });
    const sheet = await chooseCopy(page, pdf("cancelar.pdf", 4));
    await expect(sheet.getByText(/^Envio interrompido em \d+%\.$/).first()).toBeVisible({ timeout: 60_000 });
    expect(seen.parts.filter((one) => one.status === 200)).toHaveLength(2);

    await sheet.getByRole("button", { name: "Cancelar envio de PDF 1" }).click();
    const question = page.getByRole("alertdialog", { name: "Cancelar o envio?" });
    await expect(question).toBeVisible();
    const gone = page.waitForResponse((response) => response.request().method() === "DELETE" && response.url().includes("/uploads/"));
    await question.getByRole("button", { name: "Cancelar envio" }).click();
    expect((await gone).status()).toBe(204);
    await expect(sheet.getByRole("list", { name: "Arquivos escolhidos" })).toHaveCount(0);
    expect(seen.targets).toEqual([]);
    const state = await call(session, "get", `/contracts/${contract}`);
    expect(state.data.attachments).toEqual([]);
  });
});
