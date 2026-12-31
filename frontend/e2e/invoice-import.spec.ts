import { expect, test, type Page } from "@playwright/test";

import { aRow } from "@/features/fiscal/import/test-fixtures";
import { aFiscalProfile } from "@/features/fiscal/test/factories";
import { aPartner, pageOf } from "@/test/factories";

import { BATCH_ID, mockImports } from "./invoice-import-world";
import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

test.setTimeout(120_000);

const xml = (name = "nf-4821.xml") => ({ name, mimeType: "text/xml", buffer: Buffer.from("<nfe/>") });
const pdf = (name = "danfe-77.pdf") => ({ name, mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.4") });

async function open(page: Page, path: string, initial: Parameters<typeof mockImports>[1] = {}, handlers: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ companies: [owner] }),
    "GET /fiscal-profile": () => ({ status: 200, body: { data: aFiscalProfile() } }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    ...handlers,
  });
  const world = await mockImports(page, initial);
  const violations: string[] = [];
  page.on("console", (message) => {
    if (/Content Security Policy|Refused to/i.test(message.text())) violations.push(message.text());
  });
  page.on("pageerror", (error) => violations.push(error.message));
  await page.goto(path);
  await waitForHydration(page);
  return { world, violations };
}

const UNDER_THE_ACTION_BAR = ['[aria-label^="Cancelar "]', '[aria-label^="Tirar "]', '[aria-label^="Tentar de novo "]', '[aria-label^="Não importar "]', '[aria-label^="Desfazer "]'];

async function expectAccessible(page: Page, exclude: string[] = []) {
  expect(await wcagViolations(page, { exclude })).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Importar notas", () => {
  test("starts a batch on the first file, reviews it and shows the result", { tag: "@visual" }, async ({ page }, testInfo) => {
    const { world } = await open(page, "/fiscal/importar");
    await expect(page.getByRole("heading", { level: 1, name: "Importar notas" })).toBeVisible();
    await expectAccessible(page);

    await page.locator('input[type="file"]').setInputFiles(xml());
    await expect(page).toHaveURL(new RegExp(`/fiscal/importar/${BATCH_ID}$`), { timeout: 60_000 });
    await expect(page.getByText("nf-4821.xml").first()).toBeVisible();
    await expect(page.getByText("Nova").first()).toBeVisible();
    await expectAccessible(page, testInfo.project.name === "mobile" ? UNDER_THE_ACTION_BAR : []);

    await page.getByRole("button", { name: "Importar 1 nota" }).click();
    await expect(page.getByRole("heading", { name: /Importação concluída/ })).toBeVisible();
    await expect(page.getByRole("button", { name: "Baixar resumo (CSV)" })).toBeVisible();
    await expectAccessible(page);
    expect(world.uploads).toEqual(["nf-4821.xml"]);
    expect(world.confirmBodies).toHaveLength(1);
  });

  test("shows the not-found state for someone else's batch", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/importar/01960000-0000-7000-8000-00000000dead");
    await expect(page.getByRole("heading", { name: "Lote não encontrado" })).toBeVisible();
    await expectAccessible(page);
  });

  test("lists the open batches and keeps the limits readable", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/fiscal/importar`, { files: [{ ...(await import("@/features/fiscal/import/test-fixtures")).aRow() }] });
    await expect(page.getByRole("heading", { name: "Lotes em aberto" })).toBeVisible();
    await expect(page.getByRole("button", { name: /Abrir o lote/ })).toBeVisible();
    await expectAccessible(page);
  });

  test("discards a batch after confirming", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/importar");
    await page.locator('input[type="file"]').setInputFiles(xml());
    await expect(page).toHaveURL(new RegExp(BATCH_ID), { timeout: 60_000 });
    await page.getByRole("button", { name: "Descartar lote" }).click();
    const dialog = page.getByRole("dialog", { name: "Descartar este lote?" });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Descartar lote" }).click();
    await expect(page).toHaveURL(/\/fiscal\/importar$/, { timeout: 60_000 });
  });

  test("registers the partner of a note, filled from it, and comes back to the batch", { tag: "@visual" }, async ({ page }, testInfo) => {
    const row = aRow({
      partner_draft: {
        name: "Agro Insumos Ltda",
        document: "11222333000181",
        types: ["supplier"],
        state_registration: "123456789",
        phone: "1433334444",
        address: {
          street: "Rua das Flores",
          number: "100",
          complement: null,
          district: "Centro",
          city: "Marília",
          city_code: "3529005",
          state: "SP",
          zip: "17500000",
        },
      },
    });
    const sent: unknown[] = [];
    if (testInfo.project.name === "mobile") await page.setViewportSize({ width: 360, height: 2_400 });
    await open(page, `/fiscal/importar/${BATCH_ID}`, { files: [row] }, {
      "POST /partners": (request) => {
        sent.push(request.postDataJSON());
        const partner = aPartner({ name: "Agro Insumos Ltda" });
        Object.assign(row, { partner: { id: partner.id, name: partner.name, removed: false }, partner_draft: null });
        return { status: 201, body: { data: partner } };
      },
    });
    await page.getByRole("button", { name: "Cadastrar parceiro da nota 4821" }).click();

    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("Agro Insumos Ltda", { timeout: 60_000 });
    await expect(page.getByRole("textbox", { name: "CPF ou CNPJ (opcional)" })).toHaveValue("11.222.333/0001-81");
    await expect(page.getByRole("textbox", { name: "Rua" })).toHaveValue("Rua das Flores");
    expect(new URL(page.url()).search).toBe(
      `?lote=${BATCH_ID}&arquivo=${row.id}&retorno=${encodeURIComponent(`/fiscal/importar/${BATCH_ID}`)}`,
    );
    expect(sent).toEqual([]);
    await expectAccessible(page);

    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();
    await expect(page.getByRole("link", { name: "Agro Insumos Ltda" })).toBeVisible({ timeout: 60_000 });
    await expect(page).toHaveURL(new RegExp(`/fiscal/importar/${BATCH_ID}$`));
    expect(sent).toHaveLength(1);
    await expectAccessible(page);
  });

  test("320 px: the review has no horizontal scroll and stays accessible", { tag: "@visual" }, async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== "mobile", "the narrow case runs once, in the phone project");
    await page.setViewportSize({ width: 320, height: 700 });
    await open(page, "/fiscal/importar");
    await page.locator('input[type="file"]').setInputFiles([xml(), pdf()]);
    await expect(page.getByText("nf-4821.xml").first()).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("PDF key read in the browser (production CSP)", () => {
  test("loads the pdfjs worker under the production CSP and finds the key", { tag: "@visual" }, async ({ page }) => {
    const workerRequests: { url: string; status: number }[] = [];
    page.on("response", (response) => {
      if (/pdf\.worker/.test(response.url())) workerRequests.push({ url: response.url(), status: response.status() });
    });
    const { violations } = await open(page, "/fiscal/importar");
    await page.locator('input[type="file"]').setInputFiles(pdf());
    await expect(page).toHaveURL(new RegExp(BATCH_ID), { timeout: 60_000 });

    await expect(page.getByRole("button", { name: /Conferir os dados de danfe-77.pdf/ })).toBeVisible({ timeout: 30_000 });
    await expect.poll(() => workerRequests.length, { timeout: 30_000 }).toBeGreaterThan(0);
    expect(workerRequests.every((item) => item.status === 200 && item.url.startsWith(page.url().split("/fiscal")[0]))).toBe(true);

    await page.getByRole("button", { name: /Conferir os dados de danfe-77.pdf/ }).click();
    const dialog = page.getByRole("dialog", { name: "Conferir os dados do PDF" });
    await expect(dialog.getByText(/Achamos a chave de acesso neste PDF/)).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(violations).toEqual([]);
  });
});
