import { expect, test } from "@playwright/test";

import { aCompany, aUser, errorBody } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow, mockApi, signedIn, signedOut, storeActiveCompany, type Handlers } from "./support/mock-api";

const COMPANY = "0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10";
const A = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f55";
const target = aCompany({ id: COMPANY, name: "Fazenda Boa Vista" });
const other = aCompany({ id: "c1", name: "Cerealista Boa Safra" });
const PAGE = `/anexar?empresa=${COMPANY}&alvo=baixa&ids=${A}&tipo=comprovante`;

const settlement = {
  id: A,
  state: "ok",
  message: null,
  offset: false,
  documents_count: 0,
  limit: 10,
  partner_ids: [],
  label: { net: 5000000, settled_on: "2026-10-03", installment_number: 2, title_id: "t1", title_kind: "receivable", title_description: "Venda soja TX", partner_name: "TX" },
};

const created = {
  id: "d1",
  type: "comprovante",
  file_name: "pix.pdf",
  original_name: "pix-tx-0310.pdf",
  captured_at: null,
  version: 1,
  description: null,
  current_version: { id: "v1", number: 1, media: "pdf", content_type: "application/pdf", size_bytes: 8, sha256: "x", uploaded_by: null, uploaded_at: "2026-10-03T10:00:00Z" },
  fields: null,
  fields_source: null,
  locked_fields: [],
  links: [],
  links_count: 1,
  warnings: { divergence: null, duplicates: [] },
  fiscal_invoice_id: null,
};

function api(overrides: Handlers = {}): Handlers {
  return {
    ...signedIn({ companies: [other, target], user: aUser() }),
    "GET /attach-targets": () => ({
      status: 200,
      body: { data: { target: "settlement", types: ["comprovante", "recibo", "outro"], attach_url: null, targets: [settlement] } },
    }),
    "GET /documents/duplicates": () => ({ status: 200, body: { duplicates: [], restricted_count: 0 } }),
    "POST /documents": () => ({ status: 201, body: { data: created } }),
    ...overrides,
  };
}

test.describe("Anexar pelo assistente", () => {
  test("shows the preview, attaches one file to the link's company and ends with the chat message", { tag: "@visual" }, async ({ page }) => {
    test.setTimeout(90_000); // axe on a loaded machine is the slow step; the assertions are unchanged
    await storeActiveCompany(page, other.id);
    const headers: string[] = [];
    page.on("request", (request) => {
      if (request.url().includes("/documents") && request.method() === "POST") headers.push(request.headers()["x-company-id"] ?? "");
    });
    const calls = await mockApi(page, api());
    await page.goto(PAGE);
    const heading = page.getByRole("heading", { level: 1, name: "Anexar comprovante" });
    await expect(heading).toBeFocused();
    await expect(page.getByText("Empresa: Fazenda Boa Vista")).toBeVisible();
    await expect(page.getByText(/Este pedido é da empresa Fazenda Boa Vista/)).toBeVisible();
    await expect(page.getByText(/parcela 2 · Venda soja TX · TX/)).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.locator("input[type=file]").setInputFiles({ name: "pix-tx-0310.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.4") });
    await page.getByRole("button", { name: "Anexar 1 arquivo" }).click();
    await expect(page.getByRole("heading", { name: "Pronto. Volte à conversa e diga que terminou." })).toBeFocused();
    expect(headers).toEqual([COMPANY]);
    expect(calls.filter((call) => call === "POST /documents")).toHaveLength(1);
    expect(await page.evaluate(() => window.localStorage.getItem("active_company_id"))).toBe(other.id);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("says Link incompleto without calling the API", async ({ page }) => {
    const calls = await mockApi(page, api());
    await page.goto(`/anexar?empresa=${COMPANY}&alvo=baixa`);
    await expect(page.getByRole("heading", { name: "Link incompleto" })).toBeVisible();
    await expect(page.getByText("Peça um novo link ao assistente.")).toBeVisible();
    expect(calls.filter((call) => call.includes("attach-targets"))).toEqual([]);
  });

  test("sends a member without a session to the login, keeping the whole link", async ({ page }) => {
    await mockApi(page, signedOut);
    await page.goto(PAGE);
    await page.waitForURL(/\/entrar\?/);
    expect(new URL(page.url()).searchParams.get("retorno")).toBe(PAGE);
  });

  test("keeps the file on the list with 'Nada foi guardado' when the server fails, and retries", async ({ page }) => {
    let tries = 0;
    await storeActiveCompany(page, target.id);
    await mockApi(
      page,
      api({
        "POST /documents": () => {
          tries += 1;
          return tries === 1 ? { status: 500, body: errorBody("internal", "Erro interno.") } : { status: 201, body: { data: created } };
        },
      }),
    );
    await page.goto(PAGE);
    await page.locator("input[type=file]").setInputFiles({ name: "a.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.4") });
    await page.getByRole("button", { name: "Anexar 1 arquivo" }).click();
    await expect(page.getByText("Nada foi guardado deste arquivo.")).toBeVisible();
    await page.getByRole("button", { name: "Tentar de novo", exact: true }).click();
    await expect(page.getByRole("heading", { name: "Pronto. Volte à conversa e diga que terminou." })).toBeVisible();
  });

  test("fits a 360 px phone with the sticky button reachable by keyboard", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await storeActiveCompany(page, target.id);
    await mockApi(page, api());
    await page.goto(PAGE);
    await expect(page.getByRole("heading", { name: "Anexar comprovante" })).toBeFocused();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    for (let step = 0; step < 12; step += 1) {
      await page.keyboard.press("Tab");
      if (await page.getByRole("button", { name: "Anexar" }).evaluate((el) => el === document.activeElement)) break;
    }
    await expect(page.getByRole("button", { name: "Anexar" })).toBeFocused();
  });
});
