import { expect, test, type Page, type Request } from "@playwright/test";

import { anInputPurchase } from "@/features/finance/test/factories";
import {
  BUYER_ID,
  aFiscalProfile,
  aPurchase,
  aSale,
  aTicketParticipant,
  anExitTicket,
} from "@/features/fiscal/test/factories";
import { aPartnerListItem, anInvoice, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  dialogOverflow,
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

test.setTimeout(120_000);

const ID = "01960000-0000-7000-8000-0000000000e1";
const OP = "01960000-0000-7000-8000-0000000000f1";
const SALE_NOTE = "01960000-0000-7000-8000-0000000000e2";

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

async function open(page: Page, path: string, note: object, more: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ companies: [owner] }),
    "GET /fiscal-profile": () => ({ status: 200, body: { data: aFiscalProfile() } }),
    "GET /invoices": () => ({ status: 200, body: pageOf([{ ...base, ...note }]) }),
    "GET /invoices/*": () => ({ status: 200, body: { data: { ...base, ...note } } }),
    "GET /fiscal-notes/*/title-draft": () => ({ status: 200, body: { data: draft } }),
    "GET /categories": () => ({ status: 200, body: pageOf([]) }),
    ...more,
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
      link_suggestion: { kind: "purchase", id: OP, label: "Compra", date: "2026-10-10" },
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
    await expect(dialog.getByRole("button", { name: "Criar conta a pagar" })).toBeInViewport({ ratio: 1 });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeInViewport({ ratio: 1 });
    await expectAccessible(page);
  });

  test("a free note offers its purchase, which then takes the place of the offer", { tag: "@visual" }, async ({ page }) => {
    const read = {
      source: "xml",
      signature: "valid",
      duplicatas: { state: "read", count: 2, total: 2_100_000 },
      retained_until: "2031-12-31",
      retention_ended: false,
    };
    const registered = { id: OP, purchased_on: "2026-10-28", status: "pending", opened_from_note: true };
    let now: object = { purchase: null };
    await open(page, `/fiscal/notas/${ID}`, read, {
      "GET /invoices/*": () => ({ status: 200, body: { data: { ...base, ...read, ...now } } }),
    });
    const offer = page.getByRole("region", { name: "O que fazer com esta nota" });
    await expect(offer.getByRole("link", { name: "Registrar compra de grão a partir da nota" })).toHaveAttribute(
      "href",
      `/comercial/compras/nova?nota=${ID}`,
    );
    await expect(offer.getByRole("button", { name: "Criar conta a pagar a partir das duplicatas" })).toBeVisible();
    await expect(offer.getByRole("link", { name: "Ligar a uma compra já registrada" })).toBeVisible();
    await expectAccessible(page);

    now = { purchase: registered };
    await page.reload();
    await waitForHydration(page);
    await expect(page.getByText("Ligando a nota…")).toBeVisible();
    await expect(offer).toHaveCount(0);
    await expectAccessible(page);

    now = { purchase: registered, operation: "purchase", operation_id: OP };
    await expect(page.getByText("Ligando a nota…")).toHaveCount(0, { timeout: 15_000 });
    await expect(page.getByRole("link", { name: "Ver a compra" })).toHaveAttribute("href", `/comercial/compras/${OP}`);
    await page.getByRole("button", { name: "Remover nota" }).click();
    const question = page.getByRole("alertdialog", { name: "Remover a nota 4821?" });
    await expect(question.getByText(/^A compra desta nota continua valendo/)).toBeVisible();
    await expect(question.getByText(/^Ela sai da lista\. Os arquivos ficam guardados até 31\/12\/2031\./)).toBeVisible();
    expect(await dialogOverflow(question)).toBeLessThanOrEqual(0);
    await expectAccessible(page);
    await question.getByRole("button", { name: "Cancelar" }).click();

    await page.getByRole("link", { name: "Editar" }).click();
    await expect(
      page.getByText("Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra."),
    ).toBeVisible();
    await expectAccessible(page);
  });

  test("a farm's free note offers the purchase of supplies, which then takes the place of the offer", { tag: "@visual" }, async ({ page }) => {
    const registered = { id: OP, purchased_on: "2026-11-12", status: "registered", opened_from_note: true };
    const read = { source: "xml", signature: "valid", purchase: null };
    let now: object = { input_purchase: null };
    await open(page, `/fiscal/notas/${ID}`, read, {
      ...signedIn({ companies: [{ ...owner, kind: "farm" }] }),
      "GET /invoices/*": () => ({ status: 200, body: { data: { ...base, ...read, ...now } } }),
    });
    const offer = page.getByRole("region", { name: "O que fazer com esta nota" });
    await expect(offer.getByRole("link")).toHaveText(["Registrar compra de insumos a partir da nota"]);
    await expectAccessible(page);

    now = { input_purchase: registered, operation: "input_purchase", operation_id: OP };
    await page.reload();
    await waitForHydration(page);
    await expect(page.getByText("Compra de insumos de 12/11/2026")).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver a compra" })).toHaveAttribute(
      "href",
      `/financeiro/compras-de-insumos/${OP}`,
    );
    await expect(offer).toHaveCount(0);
    await page.getByRole("button", { name: "Remover nota" }).click();
    const question = page.getByRole("alertdialog", { name: "Remover a nota 4821?" });
    await expect(question.getByText(/o estoque e a conta não mudam/)).toBeVisible();
    await expect(question.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await dialogOverflow(question)).toBeLessThanOrEqual(0);
    await expectAccessible(page);
  });

  test("the note of a delivery leads to its sale and joins the same purchase", { tag: "@visual" }, async ({ page }) => {
    const delivery = { number: "1301", issuer_name: "Fornecedor Exemplo", source: "xml", signature: "valid" };
    const sent: unknown[] = [];
    let link: object = {};
    await open(page, `/fiscal/notas/${ID}`, delivery, {
      "GET /invoices/*": () => ({ status: 200, body: { data: { ...base, ...delivery, ...link } } }),
      "GET /invoices/*/future-delivery": () => ({
        status: 200,
        body: {
          data: {
            company_role: "recipient",
            kind: "trip",
            invoice_note: { id: SALE_NOTE, number: "1234" },
            link_suggestion: { kind: "input_purchase", id: OP },
            another_input_purchase: false,
          },
        },
      }),
      "GET /input-purchases/*": () => ({ status: 200, body: { data: anInputPurchase({ id: OP }) } }),
      "PATCH /invoices/*": (request) => {
        sent.push(request.postDataJSON());
        link = { operation: "input_purchase", operation_id: OP };
        return { status: 200, body: { data: { ...base, ...delivery, ...link } } };
      },
    });
    await expect(page.getByRole("link", { name: "nota 1234" })).toHaveAttribute("href", `/fiscal/notas/${SALE_NOTE}`);
    await expect(
      page.getByText("A nota 1234, desta mesma venda, já está em uma compra. Vincule esta nota à mesma compra."),
    ).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Vincular" }).click();
    await expect(page.getByText("Nota vinculada.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Compra de insumos", exact: true })).toBeFocused();
    expect(sent).toEqual([{ operation: "input_purchase", operation_id: OP, expected_operation_id: null }]);
    await expectAccessible(page);
  });

  test("a sale for future delivery says so, and its second purchase is warned", { tag: "@visual" }, async ({ page }) => {
    const bought = { company_role: "recipient", link_suggestion: null };
    let sale: object = { ...bought, kind: "invoice", invoice_note: null, another_input_purchase: false };
    await open(page, `/fiscal/notas/${ID}`, { operation: "input_purchase", operation_id: OP }, {
      "GET /invoices/*/future-delivery": () => ({ status: 200, body: { data: sale } }),
    });
    await expect(page.getByText("Venda para entrega futura: a mercadoria vem em outras notas.")).toBeVisible();
    await expectAccessible(page);

    sale = {
      ...bought,
      kind: "trip",
      invoice_note: { id: SALE_NOTE, number: "1234" },
      another_input_purchase: true,
    };
    await page.reload();
    await waitForHydration(page);
    await expect(page.getByText(/^A nota 1234, desta mesma venda, está em outra compra de insumos\./)).toBeVisible();
    await expectAccessible(page);
  });

  test("an own note is linked to the sale of its exit ticket", { tag: "@visual" }, async ({ page }) => {
    const own = {
      source: "xml",
      signature: "valid",
      company_role: "issuer",
      number: "1203",
      issuer_name: "Cerealista Boa Safra",
      recipient_document: "98765432000198",
    };
    const ticket = anExitTicket();
    const sales = [
      aSale({ id: OP, ticket_id: ticket.id, harvest_name: "Milho 2025", quantity: 18_000_000 }),
      aSale({ id: "s2", ticket_id: ticket.id, harvest_name: "Milho 2026", quantity: 12_000_000 }),
    ];
    const asks = (request: Request, name: string) => new URL(request.url()).searchParams.has(name);
    await open(page, `/fiscal/notas/${ID}`, own, {
      "GET /partners": () => ({
        status: 200,
        body: pageOf([aPartnerListItem({ id: BUYER_ID, document: own.recipient_document })]),
      }),
      "GET /tickets": (request) => ({ status: 200, body: pageOf(asks(request, "direction") ? [ticket] : [], 20) }),
      "GET /sales": (request) => ({ status: 200, body: pageOf(asks(request, "ticket_id") ? sales : []) }),
      "PATCH /invoices/*": () => ({
        status: 200,
        body: { data: { ...base, ...own, operation: "sale", operation_id: OP } },
      }),
    });
    await page.getByRole("button", { name: "Ligar a um ticket" }).click();
    const dialog = page.getByRole("dialog", { name: "Ligar a um ticket" });
    await dialog.getByRole("radio", { name: "Ticket 48301 · 30/10/2026" }).click();
    await dialog.getByRole("radio", { name: /^Milho 2025, 300,00\ssc$/ }).click();
    await expect(dialog.getByRole("button", { name: "Ligar a nota" })).toBeInViewport();
    expect(await dialogOverflow(dialog)).toBeLessThanOrEqual(0);
    await expectAccessible(page);

    await dialog.getByRole("button", { name: "Ligar a nota" }).click();
    await expect(page.getByText("Nota 1203 ligada à venda do ticket 48301.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Venda", exact: true })).toBeFocused();
  });

  test("a producer's note is tied to its entry ticket and untied", { tag: "@visual" }, async ({ page }) => {
    const entry = anExitTicket({
      direction: "inbound",
      scale_code: "48213",
      second_weighing_at: "2026-10-28T13:00:00Z",
      final_weight_kg: "29700",
      participants: [aTicketParticipant({ partner_type: "producer", partner_name: "João Exemplo" })],
    });
    const tied = { id: entry.id, code: "48213", day: "2026-10-28", weight_kg: "29700", inbound: true, removed: false };
    const producers = { source: "xml", signature: "valid", operation: "purchase", operation_id: OP };
    let ticket: typeof tied | null = null;
    await open(page, `/fiscal/notas/${ID}`, producers, {
      "GET /invoices/*": () => ({ status: 200, body: { data: { ...base, ...producers, ticket } } }),
      "GET /partners": () => ({ status: 200, body: pageOf([]) }),
      "GET /purchases/*": () => ({ status: 200, body: { data: aPurchase({ id: OP }) } }),
      "GET /tickets": () => ({ status: 200, body: pageOf([entry], 20) }),
      "PUT /invoices/*/ticket": () => {
        ticket = tied;
        return { status: 200, body: { data: tied } };
      },
      "DELETE /invoices/*/ticket": () => {
        ticket = null;
        return { status: 204 };
      },
    });
    await page.getByRole("button", { name: "Ligar a um ticket" }).click();
    const dialog = page.getByRole("dialog", { name: "Ligar a um ticket" });
    await expect(dialog.getByText(/^Esta nota já está ligada a uma compra: /)).toBeVisible();
    await dialog.getByRole("radio", { name: "Ticket 48213 · 28/10/2026" }).click();
    await expect(dialog.getByRole("button", { name: "Ligar a nota" })).toBeInViewport();
    expect(await dialogOverflow(dialog)).toBeLessThanOrEqual(0);
    await expectAccessible(page);

    await dialog.getByRole("button", { name: "Ligar a nota" }).click();
    await expect(page.getByText("Nota ligada ao ticket 48213.")).toBeVisible();
    const line = page.getByRole("link", { name: /^Ticket 48213 · 28\/10\/2026 · 29\.700\skg$/ });
    await expect(line).toBeFocused();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Mais ações" }).click();
    await page.getByRole("menuitem", { name: "Desligar do ticket" }).click();
    const confirm = page.getByRole("alertdialog", { name: "Desligar a nota do ticket 48213?" });
    await confirm.getByRole("button", { name: "Desligar do ticket" }).click();
    await expect(page.getByText("Nota desligada do ticket.")).toBeVisible();
    await expect(line).toHaveCount(0);
  });
});
