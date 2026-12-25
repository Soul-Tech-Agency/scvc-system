import { readFileSync } from "node:fs";
import { join } from "node:path";

import { expect, test, type Page } from "@playwright/test";

import { TITLE_ID, aSettlement, aTitle, anAccount, anInstallment } from "@/features/finance/test/factories";
import { aDocument, aProof, aSettlementBlock, documentsOf } from "@/test/finance-documents/factories";
import { aCategory, someSettings } from "@/features/finance/test/factories";
import { aPartner, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { API_URL, horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const SETTLEMENT_ID = aSettlement().id;
const paid = aTitle({
  has_settlements: true,
  status: "settled",
  settled_amount: 184_000,
  open_amount: 0,
  installments: [anInstallment({ settled: 184_000, open: 0, status: "settled" })],
  settlements: [{ ...aSettlement({ amount: 184_000, net: 184_000, settled_on: "2026-11-13" }), documents_count: 1, receipt_missing: false }],
  indicators: { missing_receipt: false, missing_invoice: true, receipt_mismatch: false },
  documents_count: 2,
  documents_restricted: false,
} as unknown as Parameters<typeof aTitle>[0]);
const unpaidProof = aTitle({
  has_settlements: true,
  settlements: [{ ...aSettlement({ settled_on: "2026-11-13" }), documents_count: 0, receipt_missing: true }],
  indicators: { missing_receipt: true, missing_invoice: false, receipt_mismatch: true },
  documents_count: 0,
} as unknown as Parameters<typeof aTitle>[0]);

function handlers(title: ReturnType<typeof aTitle>, extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ name: "CPFL" })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ name: "CPFL" }) } }),
    "GET /finance/settings": () => ({ status: 200, body: { data: someSettings() } }),
    "GET /titles": () => ({
      status: 200,
      body: { data: [title], meta: { page: 1, per_page: 20, total: 1, totals: { open_amount: 0, overdue_amount: 0 } } },
    }),
    "GET /titles/*": () => ({ status: 200, body: { data: title } }),
    "GET /titles/*/documents": () => ({
      status: 200,
      body: {
        data: documentsOf({
          own: [aDocument({ original_name: "nf-4821.xml" })],
          settlements: [aSettlementBlock({ settlement_id: SETTLEMENT_ID, documents: [aProof({ warnings: { divergence: { amount: 184_000, linked_net_total: 190_000, settlements: [{ id: SETTLEMENT_ID, net: 190_000 }] }, duplicates: [] } })] })],
        }),
      },
    }),
    "GET /documents/duplicates": () => ({ status: 200, body: { duplicates: [], restricted_count: 0 } }),
    "GET /withdrawals": () => ({ status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }),
    ...extra,
  };
}

async function open(page: Page, path: string, map: Handlers) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, map);
  await page.route(`${API_URL}/documents**`, async (route) => {
    const request = route.request();
    if (request.method() === "OPTIONS") {
      await route.fulfill({
        status: 204,
        headers: {
          "access-control-allow-origin": request.headers().origin ?? "",
          "access-control-allow-credentials": "true",
          "access-control-allow-headers": "content-type, x-company-id, idempotency-key, accept",
          "access-control-allow-methods": "GET, POST, PATCH, DELETE, OPTIONS",
        },
      });
      return;
    }
    await route.fallback();
  });
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

async function expectAccessible(page: Page) {
  await page.mouse.move(0, 0);
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Documentos da conta", () => {
  test.setTimeout(120_000);
  test("shows the section, the indicators and the receipt column", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, handlers(paid));
    await expect(page.getByRole("heading", { level: 2, name: "Documentos (2)" })).toBeVisible();
    await expect(page.getByText("nf-4821.xml")).toBeVisible();
    await expect(page.getByText("Sem nota fiscal")).toBeVisible();
    await expect(page.getByText("Divergência de valor").first()).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Baixas" })).toBeVisible();
    await expectAccessible(page);
  });

  test("attaches a document with an Idempotency-Key and shows the result", { tag: "@visual" }, async ({ page }) => {
    let key: string | null = null;
    let body = "";
    await open(
      page,
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
      handlers(paid, {
        "POST /documents": (request) => {
          key = request.headers()["idempotency-key"] ?? null;
          body = request.postData() ?? "";
          return { status: 201, body: { data: aDocument({ id: "new" }) } };
        },
      }),
    );
    await page.getByRole("button", { name: "Anexar documento" }).click();
    const dialog = page.getByRole("dialog", { name: "Anexar documento a Energia de setembro" });
    await expect(dialog).toBeVisible();
    await expectAccessible(page);
    await dialog.locator("input[type=file]").setInputFiles({ name: "boleto energia.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.4") });
    await dialog.getByRole("combobox", { name: /Tipo do documento/ }).click();
    await page.getByRole("option", { name: "Outro" }).click();
    await dialog.getByRole("button", { name: "Anexar", exact: true }).click();
    await expect(page.getByText("Documento anexado.")).toBeVisible();
    expect(key).toMatch(/^[0-9a-f-]{36}$/);
    expect(body).toContain('filename="boleto energia.pdf"');
  });

  test("keeps the baixa and offers to send the receipt again", { tag: "@visual" }, async ({ page }) => {
    let uploads = 0;
    await open(
      page,
      `/financeiro/contas-a-pagar/${unpaidProof.id}`,
      handlers(unpaidProof, {
        "POST /settlements": () => ({ status: 201, body: { data: aSettlement() } }),
        "POST /documents": () => {
          uploads += 1;
          return uploads === 1
            ? { status: 500, body: { error: { code: "internal", message: "Erro interno. Tente novamente.", field: null } } }
            : { status: 201, body: { data: aDocument({ id: "new" }) } };
        },
      }),
    );
    await page.getByRole("button", { name: "Dar baixa", exact: true }).first().click();
    const dialog = page.getByRole("dialog", { name: /Dar baixa em/ });
    await dialog.getByRole("button", { name: /Comprovante \(opcional\)/ }).click();
    await dialog.locator("input[type=file]").setInputFiles({ name: "pix.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.4") });
    await expectAccessible(page);
    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();
    await expect(page.getByRole("alert").filter({ hasText: "O comprovante não foi enviado." })).toBeVisible();
    await expectAccessible(page);
    await page.getByRole("button", { name: "Tentar enviar de novo" }).click();
    await expect(page.getByText("Baixa registrada. Comprovante anexado.")).toBeVisible();
    expect(uploads).toBe(2);
  });

  test("filters the list by receipt, invoice and mismatch and marks the rows", { tag: "@visual" }, async ({ page }) => {
    const queries: string[] = [];
    await open(
      page,
      "/financeiro/contas-a-pagar?comprovante=sem&nota=com&divergencia=com",
      handlers(unpaidProof, {
        "GET /titles": (request) => {
          queries.push(new URL(request.url()).search);
          return { status: 200, body: { data: [unpaidProof], meta: { page: 1, per_page: 20, total: 1, totals: { open_amount: 0, overdue_amount: 0 } } } };
        },
      }),
    );
    await expect(page.getByText("Sem comprovante").first()).toBeVisible();
    await expect(page.getByText("Divergência de valor").first()).toBeVisible();
    await expect
      .poll(() => queries.some((q) => q.includes("receipt=without") && q.includes("invoice=with") && q.includes("mismatch=true")))
      .toBe(true);
    await expectAccessible(page);
  });

  test("is silent for a payroll account without Folha and keeps the indicators", { tag: "@visual" }, async ({ page }) => {
    const payroll = aTitle({
      indicators: { missing_receipt: true, missing_invoice: true, receipt_mismatch: false },
      documents_restricted: true,
      payroll: true,
    } as unknown as Parameters<typeof aTitle>[0]);
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, handlers(payroll));
    await expect(page.getByRole("heading", { level: 2, name: "A conta" })).toBeVisible();
    await expect(page.getByRole("heading", { name: /Documentos/ })).toHaveCount(0);
    await expect(page.getByText("Sem nota fiscal")).toBeVisible();
    await expectAccessible(page);
  });

  test("decodes a real HEIC photo under the production CSP and sends a JPEG with only the capture date", async ({ page }) => {
    const violations: string[] = [];
    page.on("console", (message) => {
      if (/Content Security Policy|Refused to/i.test(message.text())) violations.push(message.text());
    });
    let body: Buffer | null = null;
    await open(
      page,
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
      handlers(paid, {
        "POST /documents": (request) => {
          body = request.postDataBuffer();
          return { status: 201, body: { data: aDocument({ id: "new" }) } };
        },
      }),
    );
    await page.getByRole("button", { name: "Anexar documento" }).click();
    const dialog = page.getByRole("dialog", { name: "Anexar documento a Energia de setembro" });
    await dialog.locator("input[type=file]").setInputFiles({
      name: "IMG_0001.HEIC",
      mimeType: "image/heic",
      buffer: readFileSync(join(__dirname, "assets", "sample.heic")),
    });
    await expect(dialog.getByText("IMG_0001.jpg", { exact: true })).toBeVisible({ timeout: 60_000 });
    await dialog.getByRole("combobox", { name: /Tipo do documento/ }).click();
    await page.getByRole("option", { name: "Outro" }).click();
    await dialog.getByRole("button", { name: "Anexar", exact: true }).click();
    await expect(page.getByText("Documento anexado.")).toBeVisible();
    expect(violations).toEqual([]);
    const text = (body as Buffer | null)?.toString("latin1") ?? "";
    expect(text).toContain('filename="IMG_0001.jpg"');
    expect(text).toContain("Content-Type: image/jpeg");
    expect(text).toContain('name="captured_at"\r\n\r\n2026-10-14T09:30:05-03:00');
    expect(text).not.toContain("Exif");
  });

  test("shows the first problem on submit and keeps the buttons in view", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, handlers(paid));
    await page.getByRole("button", { name: "Anexar documento" }).click();
    const dialog = page.getByRole("dialog", { name: "Anexar documento a Energia de setembro" });
    await dialog.getByRole("combobox", { name: /Tipo do documento/ }).click();
    await page.getByRole("option", { name: "Nota fiscal" }).click();
    const attach = dialog.getByRole("button", { name: "Anexar", exact: true });
    await expect(attach).toBeInViewport();
    const licenses = dialog.getByRole("link", { name: "Licenças do conversor HEIC, abre em nova aba", exact: true });
    await expect(licenses).toHaveAccessibleName("Licenças do conversor HEIC, abre em nova aba");
    await attach.click();
    await expect(dialog.getByText("Escolha o arquivo.")).toBeInViewport();
    await expect(dialog.locator("input[type=file]")).toBeFocused();
    await expectAccessible(page);
  });

  test("lists each baixa's comprovante on its own line under the row", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, handlers(unpaidProof));
    await expect(page.getByRole("heading", { level: 2, name: "Baixas" })).toBeVisible();
    await expect(page.getByText("Sem comprovante").first()).toBeVisible();
    await expect(page.getByRole("button", { name: /Anexar comprovante à baixa de/ }).first()).toBeVisible();
    await expect(page.getByRole("button", { name: /Estornar a baixa/ }).first()).toBeVisible();
    await expectAccessible(page);
  });

  test("has no sideways scroll in the Baixas table and shows Estornar at 1280 and 1440", async ({ page }) => {
    for (const width of [1280, 1440]) {
      await page.setViewportSize({ width, height: 900 });
      await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, handlers(unpaidProof));
      const region = page.getByRole("region", { name: "Baixas da conta" });
      await expect(region).toBeVisible();
      const sizes = await region.evaluate((element) => ({ scroll: element.scrollWidth, client: element.clientWidth }));
      expect(sizes.scroll).toBe(sizes.client);
      const button = page.getByRole("button", { name: /Estornar a baixa/ }).first();
      const box = await button.boundingBox();
      const area = await region.boundingBox();
      expect(box && area && box.x + box.width <= area.x + area.width).toBe(true);
    }
  });

  test("lets the Dar baixa dialog reflow without sideways scroll at 320 px", async ({ page }) => {
    for (const height of [800, 256]) {
      await page.setViewportSize({ width: 320, height });
      await open(page, `/financeiro/contas-a-pagar/${unpaidProof.id}`, handlers(unpaidProof));
      await page.getByRole("button", { name: "Dar baixa", exact: true }).first().click();
      const dialog = page.getByRole("dialog", { name: /Dar baixa em/ });
      const extras = dialog.getByRole("button", { name: /Juros, multa ou desconto/ });
      await expect(extras).toBeVisible();
      await extras.click();
      await expect(dialog.getByRole("textbox", { name: /Juros e multa/ })).toBeAttached();
      const sizes = await dialog.evaluate((element) => ({ scroll: element.scrollWidth, client: element.clientWidth }));
      expect(sizes.scroll).toBeLessThanOrEqual(sizes.client);
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    }
  });

  const longName = (length: number) => `${"comprovante-pix-banco-".repeat(5).slice(0, length - 4)}.pdf`;
  const threeInstallments = aTitle({
    amount: 37_037_034,
    open_amount: 37_037_034,
    installments: [1, 2, 3].map((number) => anInstallment({ number, due_on: `2026-${String(10 + number).padStart(2, "0")}-02`, amount: 12_345_678, open: 12_345_678 })),
  });
  const reflowCases: { name: string; title: ReturnType<typeof aTitle>; extra?: Handlers; file?: string }[] = [
    { name: "a 30-character receipt name", title: unpaidProof, file: longName(30) },
    { name: "a 60-character receipt name", title: unpaidProof, file: longName(60) },
    { name: "a 93-character receipt name", title: unpaidProof, file: longName(93) },
    { name: "three parcelas", title: threeInstallments },
    {
      name: "a 56-character account name",
      title: unpaidProof,
      extra: { "GET /accounts": () => ({ status: 200, body: pageOf([anAccount({ name: "Cooperativa de Crédito Rural Sicredi Agência CentroSul 1" })]) }) },
    },
  ];
  for (const reflow of reflowCases) {
    test(`keeps the Dar baixa dialog inside the screen with ${reflow.name}`, async ({ page }) => {
      for (const width of [320, 360, 768, 1440]) {
        await page.setViewportSize({ width, height: 900 });
        await open(page, `/financeiro/contas-a-pagar/${reflow.title.id}`, handlers(reflow.title, reflow.extra));
        await page.getByRole("button", { name: "Dar baixa", exact: true }).first().click();
        const dialog = page.getByRole("dialog", { name: /Dar baixa em/ });
        await expect(dialog).toBeVisible();
        if (reflow.file) {
          await dialog.getByRole("button", { name: /Comprovante \(opcional\)/ }).click();
          await dialog.locator("input[type=file]").setInputFiles({ name: reflow.file, mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.4") });
          await expect(dialog.getByText(reflow.file.slice(0, 12)).first()).toBeAttached();
        }
        const sizes = await dialog.evaluate((element) => ({ scroll: element.scrollWidth, client: element.clientWidth }));
        expect(sizes.scroll, `dialog at ${width} px`).toBeLessThanOrEqual(sizes.client);
        expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
        const outside = await dialog.evaluate((element) => {
          const box = element.getBoundingClientRect();
          return [...element.querySelectorAll<HTMLElement>("button, input:not([type=file]), [role=combobox]")]
            .filter((control) => control.getClientRects().length > 0)
            .filter((control) => {
              const bounds = control.getBoundingClientRect();
              return bounds.left < box.left - 1 || bounds.right > box.right + 1;
            })
            .map((control) => control.getAttribute("aria-label") ?? control.textContent ?? control.tagName);
        });
        expect(outside, `controls outside the dialog at ${width} px`).toEqual([]);
        if (reflow.title === threeInstallments) {
          const value = dialog.getByRole("combobox", { name: /Parcela/ }).locator("[data-slot=select-value]");
          const clipped = await value.evaluate((element) => element.scrollWidth > element.clientWidth || element.scrollHeight > element.clientHeight);
          expect(clipped, `parcela value not cut at ${width} px`).toBe(false);
          await expect(value).toContainText("123.456,78");
        }
      }
    });
  }

  test("gives the Ver vínculos links 44 px rows and wraps a long transaction at 320 px", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 800 });
    const transaction = "E60701190202611131530ABCDEF123456";
    const proof = aProof({
      id: "doc-long-transaction",
      fields: { paid_on: "2026-11-13", amount: 1_098_000, bank: "Sicredi", transaction_id: transaction },
      links: [
        { id: "l1", target: "settlement", title_id: TITLE_ID, settlement_id: SETTLEMENT_ID, settlement_reversed: false, label: "Baixa de 13/11/2026" },
        { id: "l2", target: "title", title_id: "title-other", settlement_id: null, settlement_reversed: false, label: "Aluguel de novembro" },
      ],
      links_count: 2,
    });
    await open(
      page,
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
      handlers(paid, { "GET /titles/*/documents": () => ({ status: 200, body: { data: documentsOf({ own: [], settlements: [aSettlementBlock({ settlement_id: SETTLEMENT_ID, documents: [proof] })] }) } }) }),
    );
    const summary = page.getByText(`Transação ${transaction}`);
    await expect(summary).toBeVisible();
    const sizes = await summary.evaluate((element) => ({ scroll: element.scrollWidth, client: element.clientWidth }));
    expect(sizes.scroll).toBeLessThanOrEqual(sizes.client);
    await page.getByRole("button", { name: /Ver vínculos/ }).first().click();
    const links = page.getByRole("list", { name: "Ver vínculos" }).getByRole("link");
    await expect(links).toHaveCount(2);
    for (const link of await links.all()) {
      await expect.poll(async () => (await link.boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(43.99);
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("keeps the type and the fields reachable at 320 x 256", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 256 });
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, handlers(paid));
    await page.getByRole("button", { name: "Anexar documento" }).click();
    const dialog = page.getByRole("dialog", { name: "Anexar documento a Energia de setembro" });
    await dialog.locator("input[type=file]").setInputFiles({ name: "a.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.4") });
    const type = dialog.getByRole("combobox", { name: /Tipo do documento/ });
    await type.scrollIntoViewIfNeeded();
    await expect(type).toBeInViewport();
    await type.click();
    await page.getByRole("option", { name: "Nota fiscal" }).click();
    const key = dialog.getByRole("textbox", { name: /Chave de acesso/ });
    await key.scrollIntoViewIfNeeded();
    await expect(key).toBeInViewport();
  });
});
