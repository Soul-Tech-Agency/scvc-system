import { expect, test, type Page } from "@playwright/test";

import { aFiscalProfile } from "@/features/fiscal/test/factories";
import { anInvoice, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

test.setTimeout(120_000);

const ID = "01960000-0000-7000-8000-0000000000e1";
const OP = "01960000-0000-7000-8000-0000000000f1";

const base = anInvoice({
  id: ID,
  direction: "received",
  number: "4821",
  series: null,
  issuer_name: "Agro Insumos Ltda",
  issuer_document: "98765432000110",
  recipient_name: null,
  recipient_document: null,
  operation: null,
  operation_id: null,
  issue: null,
  files: [{ kind: "received_xml", content_type: "application/xml", size: 12_000 }],
});

const draft = {
  invoice_id: ID,
  kind: "payable",
  partner: { id: "p1", name: "Agro Insumos Ltda" },
  partner_missing: false,
  installments: [
    { number: 1, due_on: "2026-11-14", amount: 1_050_000 },
    { number: 2, due_on: "2026-12-14", amount: 1_050_000 },
  ],
  total: 2_100_000,
  note_total: 2_196_000,
  description: "NF-e 4821 – Agro Insumos Ltda",
  note_mark: "signature_not_verified",
  warnings: {
    total_differs: true,
    past_due: { count: 1 },
    registered: [],
    from_producer: false,
    file_unread: false,
  },
  existing_title: null,
  draft_sha256: "abc",
};

async function open(page: Page, path: string, note: object) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ companies: [owner] }),
    "GET /fiscal-profile": () => ({ status: 200, body: { data: aFiscalProfile() } }),
    "GET /invoices": () => ({ status: 200, body: pageOf([{ ...base, ...note }]) }),
    "GET /invoices/*": () => ({ status: 200, body: { data: { ...base, ...note } } }),
    "GET /fiscal-notes/*/title-draft": () => ({ status: 200, body: { data: draft } }),
    "GET /categories": () => ({ status: 200, body: pageOf([]) }),
  });
  await page.goto(path);
  await waitForHydration(page);
}

async function expectAccessible(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

const unverified = { source: "xml", signature: "invalid", signature_problem: "digest_mismatch", protocol: null };

test.describe("Invoice import S7: notes", () => {
  test("the list shows the marks and the Sem operação badge", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/notas", unverified);
    await expect(page.getByText("Agro Insumos Ltda").locator("visible=true").first()).toBeVisible({ timeout: 30_000 });
    await expect(page.getByText("Assinatura não verificada").first()).toBeVisible();
    await expect(page.getByText("Sem operação").locator("visible=true").first()).toBeVisible();
    await expectAccessible(page);
  });

  test("the list filters by Sem operação from the URL", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/fiscal/notas?operacao=none", unverified);
    await expect(page.getByText("Sem operação").locator("visible=true").first()).toBeVisible();
    await expectAccessible(page);
  });

  test("a typed note says Sem XML, not the signature mark", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/fiscal/notas/${ID}`, { source: "pdf_typed", signature: "absent" });
    await expect(page.getByText("Digitados: sem XML")).toBeVisible();
    await expect(page.getByText("Sem XML").first()).toBeVisible();
    await expect(page.getByText("Assinatura não verificada")).toHaveCount(0);
    await expectAccessible(page);
  });

  test("the detail shows the signature verdict and the link suggestion", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/fiscal/notas/${ID}`, {
      ...unverified,
      signature_kept_by_name: "Ana Souza",
      signature_kept_at: "2026-11-02T10:00:00Z",
      link_suggestion: { kind: "purchase", id: OP, label: "Compra de grão #12", date: "2026-10-10", total: 2_196_000 },
      duplicatas: { state: "read", count: 2, total: 2_100_000 }, title: null,
    });
    await expect(page.getByText("Sugestão de vínculo")).toBeVisible();
    await expect(page.getByRole("button", { name: "Vincular" })).toBeVisible();
    await expect(page.getByText(/Não verificada: mantida por Ana Souza/)).toBeVisible();
    await expect(page.getByRole("heading", { name: "Duplicatas" })).toBeVisible();
    await expectAccessible(page);
  });

  test("the duplicatas dialog previews the installments", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/fiscal/notas/${ID}`, {
      source: "xml",
      signature: "valid",
      duplicatas: { state: "read", count: 2, total: 2_100_000 }, title: null,
    });
    await page.getByRole("button", { name: "Criar conta a pagar a partir das duplicatas" }).click();
    const dialog = page.getByRole("dialog");
    await expect(dialog.getByText(/A soma das parcelas/)).toBeVisible();
    await expect(dialog.getByText("1 parcela tem vencimento no passado.")).toBeVisible();
    await expect(dialog.getByRole("table", { name: "Parcelas das duplicatas" })).toBeVisible();
    await expectAccessible(page);
  });
});
