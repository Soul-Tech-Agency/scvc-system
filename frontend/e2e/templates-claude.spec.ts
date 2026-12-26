import { readFileSync } from "node:fs";
import path from "node:path";

import { expect, test, type Page } from "@playwright/test";

import { PRESETS } from "@/features/printable_forms/lib/design";
import { CATALOG, LIMITS, SVG_PAGE, TEMPLATE_ID, aDefinition, aPublishedTemplate, aTemplate, anImage } from "@/features/printable_forms/test/factories";
import { aCompany } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, signedOut, storeActiveCompany, type Handlers } from "./support/mock-api";
import { sessionEndsOnUnauthorized } from "./support/session-ends";

const LINKED = "0193a000-0000-7000-8000-0000000000d2";
const active = aCompany({ id: "g1", name: "Cerealista Dona", assistant_enabled: true });
const linked = aCompany({ id: LINKED, name: `Cerealista Rio Verde ${"W".repeat(40)}` });
const PAGE = `/formularios/modelos/${TEMPLATE_ID}/imagens/enviar?empresa=${LINKED}`;
const LONG_NAME = "Contrato de compra de grãos com entrega futura e preço a fixar";
const MARK = "Este rascunho tem mudanças feitas pelo Claude. Confira as páginas antes de publicar.";

function draft(rowVersion: number, marked: boolean) {
  const definition = aDefinition({ format: 2, style: marked ? PRESETS.formal : PRESETS.classico });
  return aTemplate({ name: LONG_NAME, draft: { number: 1, row_version: rowVersion, updated_at: "2026-12-25T14:32:00-03:00", definition, edited_by_assistant: marked } });
}

function handlers(overrides: Handlers = {}): Handlers {
  return {
    ...signedIn({ companies: [active, linked] }),
    "GET /assistant-connections": () => ({
      status: 200,
      body: { data: [{ id: "k1", revoked_at: null, companies: [{ company_id: active.id, removed_at: null }] }], meta: { total: 1, page: 1, per_page: 100 }, connector_url: null },
    }),
    "GET /printable-forms/limits": () => ({ status: 200, body: { data: { ...LIMITS, designed_format: true } } }),
    "GET /printable-forms/document-catalog": () => ({ status: 200, body: { data: CATALOG } }),
    "GET /printable-forms/templates/*": () => ({ status: 200, body: { data: draft(1, false) } }),
    "POST /printable-forms/templates/document-preview": () => ({
      status: 200,
      body: { data: { pages: [SVG_PAGE], page_count: 1, too_long: false, details: [], warnings: [], page_starts: ["body.0"] } },
    }),
    ...overrides,
  };
}

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

test.describe("Asking Claude for a change", () => {
  test("opens the box with the requests and comes back to a marked draft", { tag: "@visual" }, async ({ page }) => {
    test.setTimeout(90_000);
    let changed = false;
    await storeActiveCompany(page, active.id);
    await mockApi(page, handlers({ "GET /printable-forms/templates/*": () => ({ status: 200, body: { data: changed ? draft(2, true) : draft(1, false) } }) }));
    await page.goto(`/formularios/modelos/${TEMPLATE_ID}/editar`);
    await waitForHydration(page);
    await expect(page.locator("[data-sheet]")).toBeVisible();
    if (isPhone(page)) {
      await page.getByRole("button", { name: "Mais ações do modelo" }).click();
      await page.getByRole("menuitem", { name: "Pedir ao Claude" }).click();
    } else {
      await page.getByRole("button", { name: "Pedir ao Claude" }).click();
    }
    const box = page.getByRole("dialog", { name: "Pedir ao Claude" });
    const link = box.getByRole("link", { name: "Abrir o Claude (abre em outra aba)" });
    await expect(link).toHaveAttribute("href", "https://claude.ai");
    const label = await link.getByText("Abrir o Claude", { exact: true }).boundingBox();
    expect(label?.width ?? 0).toBeGreaterThan(40);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);

    changed = true;
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(page.getByText("O Claude mudou este rascunho.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
    await expect(page.getByText(MARK)).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Publicar" }).click();
    const dialog = page.getByRole("alertdialog");
    await expect(dialog.getByText(MARK)).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("Enviar imagem para o modelo", () => {
  const published = { "GET /printable-forms/templates/*": () => ({ status: 200, body: { data: aPublishedTemplate({ name: LONG_NAME }) } }) };

  test("sends the image to the link's company and leaves the active one as it was", { tag: "@visual" }, async ({ page }) => {
    test.setTimeout(90_000);
    const sent: string[] = [];
    page.on("request", (request) => {
      if (request.url().includes("/printable-forms/") && request.method() !== "OPTIONS") sent.push(`${request.method()} ${request.headers()["x-company-id"]}`);
    });
    await storeActiveCompany(page, active.id);
    const calls = await mockApi(page, handlers({ ...published, "POST /printable-forms/images": () => ({ status: 201, body: { data: anImage({ name: "logo" }) } }) }));
    await page.goto(PAGE);
    await waitForHydration(page);
    await expect(page.getByText(linked.name, { exact: true })).toBeVisible();
    await expect(page.getByText(LONG_NAME, { exact: true })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Menu principal" })).toHaveCount(0);
    await expect(page.getByText(active.name)).toHaveCount(0);
    expect(calls.filter((call) => /^(POST|PUT|PATCH|DELETE) \/printable-forms/.test(call))).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);

    await page.locator("input[type=file]").setInputFiles({ name: "logo.png", mimeType: "image/png", buffer: readFileSync(path.join(__dirname, "assets/logo.png")) });
    await expect(page.getByRole("textbox", { name: "Nome da imagem" })).toHaveValue("logo");
    await page.getByRole("button", { name: "Enviar imagem" }).click();
    await expect(page.getByText("Imagem enviada. Volte à conversa e diga ao Claude onde colocar.")).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    expect([...new Set(sent)].sort()).toEqual([`GET ${LINKED}`, `POST ${LINKED}`]);
    expect(await page.evaluate(() => window.localStorage.getItem("active_company_id"))).toBe(active.id);
  });

  test("goes to the login without a session and keeps the whole link", async ({ page }) => {
    await mockApi(page, signedOut);
    await page.goto(PAGE);
    await page.waitForURL(/\/entrar\?/);
    expect(new URL(page.url()).searchParams.get("retorno")).toBe(PAGE);
  });

  test("goes to the login when the session ends in the middle of the sending", async ({ page }) => {
    await storeActiveCompany(page, active.id);
    await mockApi(
      page,
      sessionEndsOnUnauthorized(
        handlers({ ...published, "POST /printable-forms/images": () => ({ status: 401, body: { error: { code: "unauthenticated", message: "Entre de novo.", field: null } } }) }),
      ),
    );
    await page.goto(PAGE);
    await waitForHydration(page);
    await page.locator("input[type=file]").setInputFiles({ name: "logo.png", mimeType: "image/png", buffer: readFileSync(path.join(__dirname, "assets/logo.png")) });
    await expect(page.getByRole("textbox", { name: "Nome da imagem" })).toHaveValue("logo");
    await page.getByRole("button", { name: "Enviar imagem" }).click();
    await page.waitForURL(/\/entrar\?/);
    expect(new URL(page.url()).searchParams.get("retorno")).toBe(PAGE);
  });
});
