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

  const cell = (text: string) => ({ content: [{ type: "text" as const, text }] });
  const priced = (look: "lines" | "grid" | "bands"): DocumentDefinition["body"][number] => ({
    type: "table",
    look,
    header_row: true,
    columns: [
      { width: 1, align: "left" },
      { width: 2, align: "left" },
      { width: 1, align: "right" },
    ],
    rows: [
      [cell("Item"), cell("Descrição"), cell("Valor")],
      [cell("Frete"), cell(clause), cell("R$ 1.200,00")],
      [cell("Classificação"), { content: [{ type: "variable", key: "partner.name" }] }, cell("W".repeat(60))],
    ],
  });

  test("shows tables of each look inside the page without axe violations", { tag: "@visual" }, async ({ page }) => {
    const [title, parties] = aDefinition().body;
    await openDesigned(page, aDesigned({ body: [title, priced("lines"), parties, priced("grid"), aDesigned().body[2], priced("bands"), parties] }));
    await expect(page.getByRole("columnheader", { name: "Item" })).toHaveCount(3);
    const share = await page.locator("[data-table] tr:first-child").first().evaluate((row) => {
      const [first, second] = [...row.children].map((each) => each.getBoundingClientRect().width);
      return second / first;
    });
    expect(share).toBeCloseTo(2, 1);
    const after = await page.locator("[data-table] + p").evaluateAll((texts) => texts.map((text) => Number.parseFloat(getComputedStyle(text).paddingTop)));
    expect(Math.min(...after)).toBeGreaterThan(2);
    const wider = await page.locator("[data-table]").evaluateAll(
      (tables) => tables.filter((table) => [...table.querySelectorAll("td, p")].some((node) => node.getBoundingClientRect().right > table.getBoundingClientRect().right + 1)).length,
    );
    expect(wider).toBe(0);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("inserts a table, writes in it with the keyboard and changes it in its card", { tag: "@visual" }, async ({ page }) => {
    await openDesigned(page);
    await page.getByRole("button", { name: "Inserir", exact: true }).click();
    await page.getByRole("menuitem", { name: "Inserir tabela" }).click();
    await page.getByRole("dialog", { name: "Inserir tabela" }).getByRole("button", { name: "Inserir" }).click();
    const text = page.getByRole("textbox", { name: "Texto do documento" });
    await expect(text).toBeFocused();
    await page.keyboard.type("Item");
    await page.keyboard.press("Tab");
    await page.keyboard.type("Valor");
    await page.keyboard.press("Tab");
    await page.keyboard.type("Soja");
    await expect(page.getByRole("cell", { name: "Soja" })).toBeVisible();
    await expect(page.getByRole("columnheader", { name: "Valor" })).toBeVisible();
    await openSettings(page);
    const card = page.getByRole("region", { name: "Tabela" });
    await card.getByRole("button", { name: "Adicionar coluna" }).click();
    await card.getByRole("textbox", { name: "Coluna 2: largura" }).fill("3");
    await expect(card.getByText("60% da linha")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  for (const colorScheme of ["light", "dark"] as const) {
    test(`shows a block it doesn't know as a fixed box in ${colorScheme}`, { tag: "@visual" }, async ({ page }) => {
      await page.emulateMedia({ colorScheme });
      const unknown = { type: "chart", source: "invented" } as unknown as DocumentDefinition["body"][number];
      const [title, parties, ...rest] = aDesigned().body;
      await openDesigned(page, aDesigned({ body: [title, parties, unknown, ...rest] }));
      const box = page.getByRole("group", { name: "Este trecho ainda não pode ser editado aqui." });
      await expect(box.getByRole("button", { name: "Mover para baixo" })).toBeVisible();
      expect(await wcagViolations(page)).toEqual([]);
      await page.getByRole("textbox", { name: "Texto do documento" }).focus();
      await page.keyboard.press("ControlOrMeta+a");
      await page.keyboard.press("Backspace");
      await expect(page.getByText(/ele ficou no lugar/)).toBeVisible();
      for (let step = 0; step < 2; step += 1) await box.getByRole("button", { name: "Mover para cima" }).click();
      await expect(box.getByRole("button", { name: "Mover para cima" })).toBeHidden();
      await expect(box.getByRole("button", { name: "Remover trecho" })).toBeVisible();
    });
  }

  test("leaves only the editor's own bar at the bottom of a phone", async ({ page }) => {
    test.skip((page.viewportSize()?.width ?? 1280) >= 768, "only on a phone");
    await openDesigned(page);
    await expect(page.getByRole("navigation", { name: "Atalhos" })).toBeHidden();
    await page.getByRole("button", { name: "Inserir", exact: true }).click();
    await page.getByRole("menuitem", { name: "Inserir tabela" }).click();
    const dialog = page.getByRole("dialog", { name: "Inserir tabela" });
    const height = page.viewportSize()?.height ?? 0;
    await expect.poll(async () => dialog.evaluate((node) => node.getBoundingClientRect().bottom)).toBe(height);
  });

  test("keeps the tools in three rows on a phone", async ({ page }) => {
    test.skip((page.viewportSize()?.width ?? 1280) >= 768, "only on a phone");
    await page.setViewportSize({ width: 360, height: 780 });
    await openDesigned(page);
    const rows = await page
      .locator("main section")
      .first()
      .evaluate((section) => {
        const tops = [...section.querySelectorAll("button")]
          .filter((button) => button.checkVisibility() && !button.closest("[data-sheet]"))
          .map((button) => button.getBoundingClientRect().top)
          .sort((a, b) => a - b);
        return tops.filter((top, index) => index === 0 || top - tops[index - 1] > 20).length;
      });
    expect(rows).toBe(3);
    await page.locator("[data-sheet]").evaluate((sheet) => window.scrollTo(0, sheet.getBoundingClientRect().top + 200));
    const header = await page.getByRole("banner").evaluate((node) => node.getBoundingClientRect().bottom);
    await expect.poll(() => page.getByRole("toolbar", { name: "Formatação do texto" }).evaluate((node) => Math.round(node.getBoundingClientRect().top))).toBe(Math.round(header));
  });
});
