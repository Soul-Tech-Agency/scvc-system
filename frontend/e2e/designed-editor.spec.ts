import { readFileSync } from "node:fs";
import path from "node:path";

import { expect, test, type Locator, type Page } from "@playwright/test";

import type { DocumentDefinition } from "@/features/printable_forms/api/types";
import { PRESETS } from "@/features/printable_forms/lib/design";
import { CATALOG, LIMITS, SVG_PAGE, TEMPLATE_ID, aDefinition, aTemplate, anImage } from "@/features/printable_forms/test/factories";
import { aCompany } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { API_URL, horizontalOverflow, mockApi, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const PICTURE = path.join(__dirname, "assets/logo.png");
const FRONT = anImage();
const MARK = anImage({ id: "0193a000-0000-7000-8000-000000000603", name: "Marca", purpose: "logo", width_px: 600, height_px: 200 });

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

async function openDesigned(page: Page, definition = aDesigned(), serve?: (page: Page) => Promise<void>) {
  await storeActiveCompany(page, merchant.id);
  await mockApi(page, handlers(definition));
  await serve?.(page);
  await page.goto(`/formularios/modelos/${TEMPLATE_ID}/editar`);
  await waitForHydration(page);
  await expect(page.locator("[data-sheet]")).toBeVisible();
  await expect(page.getByText("A página 2 começa por aqui")).toBeVisible();
}

async function serveImages(page: Page) {
  const images = [FRONT, anImage({ id: "0193a000-0000-7000-8000-000000000602", name: `Pátio de secagem ${"W".repeat(40)}` }), MARK];
  await page.route(`${API_URL}/printable-forms/images**`, async (route) => {
    const request = route.request();
    const cors = { "access-control-allow-origin": request.headers().origin ?? "", "access-control-allow-credentials": "true", "access-control-allow-headers": "content-type, x-company-id", "access-control-allow-methods": "GET, POST, DELETE" };
    const reply = (status: number, body: unknown) => route.fulfill({ status, headers: { ...cors, "content-type": "application/json" }, body: JSON.stringify(body) });
    if (request.method() === "OPTIONS") return route.fulfill({ status: 204, headers: cors });
    if (request.method() === "POST") return reply(201, { data: FRONT });
    const purpose = new URL(request.url()).searchParams.get("purpose");
    const data = images.filter((image) => image.purpose === purpose);
    return reply(200, { data, meta: { total: data.length, page: 1, per_page: 100 } });
  });
  await page.route(`${API_URL}/printable-forms/images/*/thumbnail`, async (route) => {
    const cors = { "access-control-allow-origin": route.request().headers().origin ?? "", "access-control-allow-credentials": "true", "access-control-allow-headers": "content-type, x-company-id" };
    if (route.request().method() === "OPTIONS") return route.fulfill({ status: 204, headers: cors });
    await route.fulfill({ status: 200, headers: { ...cors, "content-type": "image/png" }, body: readFileSync(PICTURE) });
  });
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
    const after = await page.locator("[data-table] + p").evaluateAll((texts) =>
      texts.map((text) => {
        const { paddingTop, borderTopWidth, fontSize } = getComputedStyle(text);
        const point = (text.closest("[data-sheet]")?.getBoundingClientRect().width ?? 0) / 595.276;
        return (Number.parseFloat(paddingTop) + Number.parseFloat(borderTopWidth) / 2 + 0.291 * Number.parseFloat(fontSize)) / point;
      }),
    );
    expect(after).toHaveLength(2);
    for (const distance of after) expect(distance).toBeCloseTo(8, 0);
    const wider = await page.locator("[data-table]").evaluateAll(
      (tables) => tables.filter((table) => [...table.querySelectorAll("td, p")].some((node) => node.getBoundingClientRect().right > table.getBoundingClientRect().right + 1)).length,
    );
    expect(wider).toBe(0);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  for (const [layout, overrides, distances] of [
    ["designed", {}, [12, 28.3]],
    ["first", { format: 1, style: undefined, header: undefined, footer: undefined }, [6, 33.9]],
  ] as const) {
    test(`keeps the place and date and the page number where the ${layout} layout prints them`, async ({ page }) => {
      await openDesigned(page, aDesigned({ ...overrides, ...(layout === "designed" ? { style: PRESETS.classico } : {}) }));
      const measured = await page.locator("[data-closing]").evaluate((text) => {
        const sheet = text.closest("[data-sheet]") as Element;
        const point = sheet.getBoundingClientRect().width / 595.276;
        const { marginTop, fontSize } = getComputedStyle(text);
        return [Number.parseFloat(marginTop) + 0.291 * Number.parseFloat(fontSize), Number.parseFloat(getComputedStyle(sheet).paddingBottom)].map((size) => size / point);
      });
      measured.forEach((distance, index) => expect(distance).toBeCloseTo(distances[index], 0));
    });
  }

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

  const picture = (align: "left" | "center" | "right", width_mm: number): DocumentDefinition["body"][number] => ({ type: "image", image_id: FRONT.id, width_mm, align });

  test("shows images and the logo inside the page without axe violations", { tag: "@visual" }, async ({ page }) => {
    const [title, parties, ...rest] = aDesigned().body;
    await openDesigned(
      page,
      aDesigned({
        header: { logo: { source: "template", logo_id: MARK.id }, title: "CONTRATO DE COMPRA E VENDA DE GRÃOS", subtitle: "Safra 2026/27" },
        body: [title, picture("left", 40), parties, picture("right", 80), rest[0], picture("center", 160), ...rest],
      }),
      serveImages,
    );
    const text = page.getByRole("textbox", { name: "Texto do documento" });
    const images = text.getByRole("img", { name: "Fachada" });
    await expect(images).toHaveCount(3);
    await expect(page.locator('[data-page-part="header"] img')).toBeVisible();
    const boxes = await images.evaluateAll((all) =>
      all.map((image) => {
        const [own, body] = [image.getBoundingClientRect(), (image.closest(".ProseMirror") as Element).getBoundingClientRect()];
        return { share: own.width / body.width, left: own.left - body.left, right: body.right - own.right };
      }),
    );
    expect(boxes[0].share).toBeCloseTo(0.25, 1);
    expect(boxes[0].left).toBeLessThan(boxes[0].right / 4);
    expect(boxes[1].right).toBeLessThan(boxes[1].left / 4);
    expect(Math.abs(boxes[2].left - boxes[2].right)).toBeLessThan(2);
    expect(boxes[1].share).toBeCloseTo(0.5, 1);
    expect(boxes.every(({ left, right }) => left >= -1 && right >= -1)).toBe(true);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("draws the logo and the images with the measures of the print", async ({ page }) => {
    const { body } = aDesigned();
    await openDesigned(
      page,
      aDesigned({
        style: PRESETS.classico,
        header: { logo: { source: "template", logo_id: MARK.id }, title: "CONTRATO", subtitle: "Safra 2026/27" },
        body: [body[0], picture("left", 40), body[3], picture("center", 160), ...body.slice(3)],
      }),
      serveImages,
    );
    const measured = () =>
      page.locator("[data-sheet]").evaluate((sheet) => {
        const point = sheet.getBoundingClientRect().width / 595.276;
        const box = (element: Element) => element.getBoundingClientRect();
        const [logo] = sheet.querySelectorAll('[data-page-part="header"] img');
        const title = logo.nextElementSibling as Element;
        const [small, large] = sheet.querySelectorAll("[data-document-image] > img");
        const text = sheet.querySelector(".ProseMirror") as Element;
        const points = [box(logo).width, box(logo).height, box(title).left - box(logo).right, box(small).width].map((size) => size / point);
        return [...points, (100 * box(large).width) / box(text).width];
      });
    await expect.poll(async () => (await measured()).map(Math.round)).toEqual([128, 43, 12, 113, 100]);
  });

  for (const colorScheme of ["light", "dark"] as const) {
    test(`sends an image, and chooses one already sent, in ${colorScheme}`, { tag: "@visual" }, async ({ page }) => {
      await page.emulateMedia({ colorScheme });
      await openDesigned(page, aDesigned(), serveImages);
      await page.getByRole("button", { name: "Inserir", exact: true }).click();
      await page.getByRole("menuitem", { name: "Inserir imagem" }).click();
      const dialog = page.getByRole("dialog", { name: "Inserir imagem" });
      await dialog.getByLabel("Escolher arquivo").setInputFiles(PICTURE);
      await expect(dialog.getByRole("textbox", { name: "Nome da imagem" })).toHaveValue("logo");
      expect(await wcagViolations(page)).toEqual([]);
      await dialog.getByRole("button", { name: "Enviar e inserir" }).click();
      const image = page.getByRole("textbox", { name: "Texto do documento" }).getByRole("img", { name: "Fachada" });
      await expect(image).toBeVisible();
      await openSettings(page);
      const card = page.getByRole("region", { name: "Imagem" });
      await card.getByRole("button", { name: "Pequena" }).click();
      await expect(card.getByRole("textbox", { name: "Largura (mm)" })).toHaveValue("40");
      expect(await wcagViolations(page)).toEqual([]);
      await card.getByRole("button", { name: "Trocar imagem" }).click();
      const library = page.getByRole("dialog", { name: "Trocar imagem" });
      await expect(library.getByRole("radio")).toHaveCount(2);
      expect(await wcagViolations(page)).toEqual([]);
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    });
  }

  async function openWithImage(page: Page) {
    const [title, ...rest] = aDesigned().body;
    await openDesigned(page, aDesigned({ body: [title, picture("left", 40), ...rest] }), serveImages);
    const text = page.getByRole("textbox", { name: "Texto do documento" });
    const image = text.getByRole("img", { name: "Fachada" });
    await expect(image).toBeVisible();
    const blocks = () =>
      text.evaluate((node) => {
        const all = [...node.children].map((child) => (child.hasAttribute("data-document-image") ? "image" : (child.textContent ?? "")));
        return all.slice(0, all.findIndex((content) => content.startsWith("VENDEDOR")) + 1);
      });
    const [first, , last] = await blocks();
    expect(last).toContain("VENDEDOR");
    return { text, image, blocks, first, last };
  }

  async function dragInside(page: Page, from: { x: number; y: number }, to: { x: number; y: number }) {
    await page.evaluate(() => {
      for (const name of ["dragstart", "drop"]) document.addEventListener(name, () => document.body.setAttribute(`data-${name}`, "seen"), true);
    });
    await page.mouse.move(from.x, from.y);
    await page.mouse.down();
    await page.mouse.move(to.x - 20, to.y, { steps: 8 });
    await page.mouse.move(to.x, to.y, { steps: 4 });
    await page.mouse.up();
    await expect(page.locator("body[data-dragstart][data-drop]")).toBeAttached();
  }

  const middleOf = (word: Locator) =>
    word.evaluate((node) => {
      const range = document.createRange();
      range.selectNodeContents(node);
      const { x, y, width, height } = range.getClientRects()[0];
      return { x: x + width / 2, y: y + height / 2 };
    });

  test("changes nothing when the selected image is dragged inside the page", async ({ page }) => {
    test.skip((page.viewportSize()?.width ?? 0) < 768, "there is no mouse to drag with");
    const { text, image, blocks, first, last } = await openWithImage(page);
    await image.click();
    await dragInside(page, await middleOf(image.locator("..")), await middleOf(text.locator("[data-heading]").first()));
    expect(await blocks()).toEqual([first, "image", last]);
  });

  test("changes nothing when a selection with an image in it is dropped inside the page", async ({ page }) => {
    const { text, blocks, first, last } = await openWithImage(page);
    await text.locator("[data-heading]").first().click();
    await page.keyboard.press("ControlOrMeta+a");
    await expect.poll(() => page.evaluate(() => getSelection()?.toString())).toContain("VENDEDOR");
    const [from, to] = [await middleOf(text.locator("strong", { hasText: "VENDEDOR" }).first()), await middleOf(text.locator("[data-heading]").first())];
    const carried = await text.evaluate(
      (node, points) => {
        const dataTransfer = new DataTransfer();
        const send = (type: string, { x, y }: { x: number; y: number }) =>
          (document.elementFromPoint(x, y) ?? node).dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y, dataTransfer }));
        send("dragstart", points.from);
        send("drop", points.to);
        return dataTransfer.getData("text/html");
      },
      { from, to },
    );
    expect(carried).toContain("data-document-image");
    expect(await blocks()).toEqual([first, "image", last]);
  });

  test("puts what is typed after the selected image", async ({ page }) => {
    const { image, blocks, first, last } = await openWithImage(page);
    await image.click();
    await page.keyboard.type("Vista");
    await expect.poll(blocks).toEqual([first, "image", "Vista", last]);
  });

  test("puts composed and dictated text after the selected image", async ({ page }) => {
    const { image, blocks, first, last } = await openWithImage(page);
    const session = await page.context().newCDPSession(page);
    const written: string[] = [];
    for (const [accent, letter] of [["´", "é"], ["~", "ã"], ["^", "ê"]]) {
      await image.click();
      await session.send("Input.imeSetComposition", { text: accent, selectionStart: 1, selectionEnd: 1 });
      await session.send("Input.insertText", { text: letter });
      written.unshift(letter);
      await expect.poll(blocks).toEqual([first, "image", ...written, last]);
    }
    await image.click();
    await session.send("Input.insertText", { text: "ok" });
    await expect.poll(blocks).toEqual([first, "image", "ok", ...written, last]);
  });

  test("keeps the selected image when it is copied, pasted, cut or followed by Enter", async ({ page }) => {
    const { image, blocks } = await openWithImage(page);
    await image.click();
    for (const key of ["ControlOrMeta+c", "ControlOrMeta+v", "ControlOrMeta+x", "ControlOrMeta+v", "Enter"]) {
      await page.keyboard.press(key);
      expect(await blocks()).toContain("image");
    }
    await image.click();
    await page.keyboard.press("Delete");
    await expect.poll(blocks).not.toContain("image");
  });

  test("cuts a page break and pastes it back once", async ({ page }) => {
    const [title, ...rest] = aDesigned().body;
    await openDesigned(page, aDesigned({ body: [title, { type: "page_break" }, ...rest] }));
    const breaks = page.getByRole("textbox", { name: "Texto do documento" }).locator("[data-page-break]");
    await breaks.click();
    await page.keyboard.press("ControlOrMeta+c");
    await page.keyboard.press("ControlOrMeta+v");
    await expect(breaks).toHaveCount(1);
    await page.keyboard.press("ControlOrMeta+x");
    await expect(breaks).toHaveCount(0);
    await page.keyboard.press("ControlOrMeta+v");
    await expect(breaks).toHaveCount(1);
  });

  test("selects the image before Backspace removes it", async ({ page }) => {
    const { text, image, blocks, first, last } = await openWithImage(page);
    await image.click();
    await page.keyboard.type("a");
    await page.keyboard.press("Home");
    await page.keyboard.press("Backspace");
    await expect(text.locator("[data-document-image].ProseMirror-selectednode")).toBeVisible();
    expect(await blocks()).toEqual([first, "image", "a", last]);
    await page.keyboard.press("Backspace");
    await expect.poll(blocks).toEqual([first, "a", last]);
  });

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
