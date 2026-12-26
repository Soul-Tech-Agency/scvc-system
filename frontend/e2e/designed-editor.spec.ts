import { expect, test, type Page } from "@playwright/test";

import type { DocumentDefinition } from "@/features/printable_forms/api/types";
import { PRESETS } from "@/features/printable_forms/lib/design";
import { CATALOG, LIMITS, SVG_PAGE, TEMPLATE_ID, aDefinition, aTemplate } from "@/features/printable_forms/test/factories";
import { aCompany } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const merchant = aCompany({ id: "g1", name: "Cerealista Dona", kind: "grain_merchant" });
const clause = "O vendedor entrega os grãos no armazém do comprador, limpos e secos, dentro do prazo combinado entre as partes. ";

function aDesigned(overrides: Partial<DocumentDefinition> = {}): DocumentDefinition {
  const [title, parties] = aDefinition().body;
  return aDefinition({
    format: 2,
    style: PRESETS.campo,
    header: { logo: { source: "none" }, title: "CONTRATO DE COMPRA E VENDA DE GRÃOS", subtitle: "Safra 2026/27" },
    footer: { company: ["name", "document"], text: "Rio Verde, Goiás" },
    body: [
      title,
      parties,
      { type: "heading", level: 1, align: "left", content: [{ type: "text", text: "CLÁUSULA PRIMEIRA: DO OBJETO" }] },
      { type: "paragraph", align: "justify", content: [{ type: "text", text: clause.repeat(4) }] },
      { type: "heading", level: 2, align: "left", content: [{ type: "text", text: "Qualidade" }] },
      { type: "list", style: "numbered", align: "justify", items: [{ content: [{ type: "text", text: clause }] }, { content: [{ type: "text", text: "Umidade de até 14%." }] }] },
      { type: "heading", level: 1, align: "left", content: [{ type: "text", text: "CLÁUSULA SEGUNDA: DO PAGAMENTO" }] },
      { type: "paragraph", align: "justify", content: [{ type: "text", text: clause.repeat(8) }] },
      { type: "paragraph", align: "right", content: [{ type: "text", text: "Rio Verde, 25 de dezembro de 2026." }] },
    ],
    signatures: {
      lines: [
        { label: [{ type: "text", text: "VENDEDOR" }], caption: [{ type: "variable", key: "partner.name" }] },
        { label: [{ type: "text", text: "COMPRADOR" }], caption: [] },
      ],
    },
    ...overrides,
  });
}

function handlers(definition: DocumentDefinition): Handlers {
  const template = () => aTemplate({ draft: { number: 1, row_version: 1, updated_at: "2026-12-25T14:32:00-03:00", definition } });
  return {
    ...signedIn({ companies: [merchant] }),
    "GET /printable-forms/limits": () => ({ status: 200, body: { data: { ...LIMITS, designed_format: true } } }),
    "GET /printable-forms/document-catalog": () => ({ status: 200, body: { data: CATALOG } }),
    "GET /printable-forms/templates/*": () => ({ status: 200, body: { data: template() } }),
    "PUT /printable-forms/templates/*/draft": () => ({ status: 200, body: { data: template() } }),
    "POST /printable-forms/templates/document-preview": () => ({
      status: 200,
      body: {
        data: { pages: [SVG_PAGE, SVG_PAGE], page_count: 2, too_long: false, details: [], warnings: [], page_starts: ["body.0", "body.6"] },
      },
    }),
  };
}

async function openDesigned(page: Page, definition = aDesigned()) {
  await storeActiveCompany(page, merchant.id);
  await mockApi(page, handlers(definition));
  await page.goto(`/formularios/modelos/${TEMPLATE_ID}/editar`);
  await waitForHydration(page);
  await expect(page.locator("[data-sheet]")).toBeVisible();
  await expect(page.getByText("A página 2 começa por aqui")).toBeVisible();
}

async function openSettings(page: Page) {
  if ((page.viewportSize()?.width ?? 1280) < 1024) await page.getByRole("button", { name: "Ajustes" }).click();
}

test.describe("The designed editor", () => {
  test("shows the document on its page without axe violations", { tag: "@visual" }, async ({ page }) => {
    await openDesigned(page);
    expect(await page.evaluate(() => document.fonts.check('16px "Documento DejaVu Sans"'))).toBe(true);
    await expect(page.getByRole("button", { name: "Cabeçalho: CONTRATO DE COMPRA E VENDA DE GRÃOS" })).toBeVisible();
    await expect(page.locator('[data-heading="1"]').nth(1)).toHaveCSS("color", "rgb(31, 107, 58)");
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps a long word inside the sheet", async ({ page }) => {
    await openDesigned(
      page,
      aDesigned({
        header: { logo: { source: "none" }, title: "W".repeat(60), subtitle: "W".repeat(120) },
        body: [...aDesigned().body.slice(0, 6), { type: "paragraph", align: "justify", content: [{ type: "text", text: "W".repeat(400) }] }],
      }),
    );
    const wider = await page.locator("[data-sheet]").evaluate((sheet) => {
      const right = sheet.getBoundingClientRect().right;
      return [...sheet.querySelectorAll("p, button, span")].filter((node) => node.getBoundingClientRect().right > right + 1).length;
    });
    expect(wider).toBe(0);
  });

  test("changes the style and the header from the settings", { tag: "@visual" }, async ({ page }) => {
    await openDesigned(page);
    await openSettings(page);
    await page.getByRole("radio", { name: "Formal: Vinho, Liberation Serif" }).click();
    await expect(page.locator("[data-sheet]")).toHaveCSS("font-family", /Liberation Serif/);
    expect(await wcagViolations(page)).toEqual([]);
    if ((page.viewportSize()?.width ?? 1280) < 1024) {
      await page.keyboard.press("Escape");
      await expect(page.getByRole("dialog")).toHaveCount(0);
    }
    await page.getByRole("button", { name: /^Cabeçalho:/ }).click();
    await openSettings(page);
    await page.getByRole("textbox", { name: "Título", exact: true }).fill("CONTRATO");
    await expect(page.locator('[data-page-part="header"]')).toContainText("CONTRATO");
  });

  test("goes from the text to the header and to its card with the keyboard", async ({ page }) => {
    test.skip((page.viewportSize()?.width ?? 1280) < 1024, "the card is beside the page only on a wide screen");
    await openDesigned(page);
    await page.getByRole("textbox", { name: "Texto do documento" }).focus();
    await page.keyboard.press("ControlOrMeta+Home");
    await page.keyboard.press("ArrowUp");
    await expect(page.locator('[data-page-part="header"]')).toBeFocused();
    await page.keyboard.press("Alt+Enter");
    await expect(page.getByRole("switch", { name: "Mostrar cabeçalho" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.locator('[data-page-part="header"]')).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("textbox", { name: "Texto do documento" })).toBeFocused();
  });
});
