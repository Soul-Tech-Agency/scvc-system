import { randomBytes, randomUUID } from "node:crypto";
import { writeFileSync } from "node:fs";
import { crc32, deflateSync } from "node:zlib";

import { expect, test, type APIRequestContext, type Locator, type Page } from "@playwright/test";

import type { BodyBlock, DocumentDefinition, StylePreset } from "@/features/printable_forms/api/types";
import { PRESETS } from "@/features/printable_forms/lib/design";

import { footerMeasures, measuresOf, pdfPages, pdfParts, sheetLayout, startsOf } from "./support/document-layout";
import { randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG, logInViaApi, newPerson, registerViaApi } from "./support/real-backend";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";
const TOLERANCE = 1;

type Session = { page: Page; request: APIRequestContext; companyId: string };
type Json = Record<string, unknown>;
type Drawing = "wide" | "square" | "tall" | "yard" | "tower";

async function call(session: { request: APIRequestContext; companyId?: string }, method: "get" | "post" | "put" | "delete", route: string, data?: unknown) {
  const headers: Record<string, string> = { Origin: ORIGIN };
  if (session.companyId) headers["X-Company-Id"] = session.companyId;
  const response = await session.request[method](`${API_URL}${route}`, { headers, data });
  const text = await response.text();
  const body = (text ? JSON.parse(text) : {}) as { data?: Json; error?: { message: string; details?: { message: string }[] } };
  return { status: response.status(), text, data: body.data ?? {}, error: body.error };
}

async function created(session: { request: APIRequestContext; companyId?: string }, route: string, data: unknown): Promise<string> {
  let answer = await call(session, "post", route, data);
  for (let wait = 0; answer.status === 403 && wait < 20; wait += 1) {
    await new Promise((resolve) => setTimeout(resolve, 1_000));
    answer = await call(session, "post", route, data);
  }
  expect(answer.status, `${route}: ${answer.text}`).toBe(201);
  return answer.data.id as string;
}

async function owner(page: Page): Promise<Session> {
  const request = page.context().request;
  const person = await registerViaApi(request, newPerson("modelo"));
  await logInViaApi(request, person, person.email, "sign_up");
  const companyId = await created({ request }, "/companies", { name: "Cerealista Boa Colheita", document: randomCpf(), kind: "grain_merchant" });
  await page.context().addInitScript((id) => window.localStorage.setItem("active_company_id", id), companyId);
  return { page, request, companyId };
}

async function drawing(page: Page, kind: Drawing): Promise<Buffer> {
  const url = await page.evaluate((wanted) => {
    const sizes = { wide: [600, 150], square: [400, 400], tall: [200, 500], yard: [1200, 800], tower: [200, 1600] };
    const [width, height] = sizes[wanted];
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const pen = canvas.getContext("2d") as CanvasRenderingContext2D;
    const fill = (color: string, x: number, y: number, across: number, down: number) => {
      pen.fillStyle = color;
      pen.fillRect(x, y, across, down);
    };
    const silo = (x: number, floor: number, across: number, down: number) => {
      const steel = pen.createLinearGradient(x, 0, x + across, 0);
      steel.addColorStop(0, "#8d99a3");
      steel.addColorStop(0.4, "#e6ebee");
      steel.addColorStop(1, "#7c8790");
      pen.fillStyle = steel;
      pen.fillRect(x, floor - down, across, down);
      pen.beginPath();
      pen.moveTo(x - across * 0.05, floor - down);
      pen.lineTo(x + across / 2, floor - down - across * 0.35);
      pen.lineTo(x + across * 1.05, floor - down);
      pen.fill();
      for (let y = floor - down; y < floor; y += across / 6) fill("rgba(60, 72, 82, 0.35)", x, y, across, 2);
    };
    if (wanted === "yard" || wanted === "tower") {
      const sky = pen.createLinearGradient(0, 0, 0, height);
      sky.addColorStop(0, "#9cc7e6");
      sky.addColorStop(1, "#eef5f8");
      pen.fillStyle = sky;
      pen.fillRect(0, 0, width, height);
      const floor = height - Math.min(height, width) * 0.18;
      fill("#c9a959", 0, floor, width, height - floor);
      if (wanted === "yard") for (const [x, down] of [[110, 380], [390, 440], [670, 440], [950, 340]]) silo(x, floor, 180, down);
      else silo(50, floor, 100, height * 0.8);
      return canvas.toDataURL("image/png");
    }
    const side = Math.min(width, height);
    fill("#1f6b3a", 0, wanted === "tall" ? height - side : 0, side, side);
    if (wanted === "tall") fill("#d9a521", 0, 0, side, height - side - 20);
    const base = wanted === "tall" ? height - side : 0;
    pen.strokeStyle = "#f3d27a";
    pen.lineWidth = side / 22;
    pen.beginPath();
    pen.moveTo(side / 2, base + side * 0.9);
    pen.lineTo(side / 2, base + side * 0.15);
    pen.stroke();
    pen.fillStyle = "#f3d27a";
    for (let row = 0; row < 4; row += 1) {
      for (const way of [-1, 1]) {
        pen.beginPath();
        pen.ellipse(side / 2 + way * side * 0.14, base + side * (0.26 + row * 0.15), side * 0.12, side * 0.05, way * -0.7, 0, Math.PI * 2);
        pen.fill();
      }
    }
    if (wanted === "wide") {
      pen.fillStyle = "#1f6b3a";
      pen.font = "bold 62px 'Liberation Sans', Arial, sans-serif";
      pen.fillText("BOA", 178, 68);
      pen.fillText("COLHEITA", 178, 132);
    }
    return canvas.toDataURL("image/png");
  }, kind);
  return Buffer.from(url.split(",")[1], "base64");
}

function noise(side: number): Buffer {
  const chunk = (type: string, data: Buffer) => {
    const body = Buffer.concat([Buffer.from(type, "latin1"), data]);
    const frame = Buffer.alloc(8);
    frame.writeUInt32BE(data.length, 0);
    frame.writeUInt32BE(crc32(body), 4);
    return Buffer.concat([frame.subarray(0, 4), body, frame.subarray(4)]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(side, 0);
  header.writeUInt32BE(side, 4);
  header.set([8, 6], 8);
  const pixels = randomBytes(side * (side * 4 + 1));
  for (let row = 0; row < side; row += 1) pixels[row * (side * 4 + 1)] = 0;
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk("IHDR", header), chunk("IDAT", deflateSync(pixels, { level: 1 })), chunk("IEND", Buffer.alloc(0))]);
}

async function send(session: Session, name: string, purpose: "logo" | "image", buffer: Buffer) {
  const response = await session.request.post(`${API_URL}/printable-forms/images`, {
    headers: { Origin: ORIGIN, "X-Company-Id": session.companyId },
    multipart: { name, purpose, file: { name: "imagem.png", mimeType: "image/png", buffer } },
  });
  return { status: response.status(), body: (await response.json()) as { data?: { id: string }; error?: { message: string; details?: { message: string }[] } } };
}

async function sent(session: Session, name: string, purpose: "logo" | "image", buffer: Buffer): Promise<string> {
  const { status, body } = await send(session, name, purpose, buffer);
  expect(status, JSON.stringify(body)).toBe(201);
  return body.data?.id ?? "";
}

const text = (value: string) => [{ type: "text" as const, text: value }];
const heading = (value: string, level: 1 | 2 = 1): BodyBlock => ({ type: "heading", level, align: "left", content: text(value) });
const paragraph = (value: string, align: "left" | "right" | "justify" = "left"): BodyBlock => ({ type: "paragraph", align, content: text(value) });
const image = (image_id: string, width_mm: number, align: "left" | "center" | "right" = "center"): BodyBlock => ({ type: "image", image_id, width_mm, align });
const table = (rows: string[][]): BodyBlock => ({
  type: "table",
  look: "bands",
  header_row: true,
  columns: rows[0].map((_, index) => ({ width: index === 0 ? 3 : 2, align: index === 0 ? "left" : "right" })),
  rows: rows.map((row) => row.map((cell) => ({ content: text(cell) }))),
});

const OBJECT = "O vendedor vende ao comprador soja em grãos da safra 2026/27, limpa e seca, posta no armazém do comprador em Rio Verde, dentro do prazo combinado entre as partes.";
const PAYMENT = "O comprador paga em até 30 dias depois da entrega de cada carga, por depósito na conta do vendedor, pelo peso líquido do romaneio de entrada.";
const ROWS = [
  ["Produto", "Quantidade", "Preço por saca", "Total"],
  ["Soja em grãos", "1.000 sacas", "R$ 120,00", "R$ 120.000,00"],
  ["Milho em grãos", "500 sacas", "R$ 58,00", "R$ 29.000,00"],
];
const SIGNATURES: DocumentDefinition["signatures"] = {
  lines: [
    { label: text("VENDEDOR"), caption: text("João da Silva") },
    { label: text("COMPRADOR"), caption: text("Cerealista Boa Colheita") },
  ],
};

function definitionOf(preset: StylePreset, logo: string, body: BodyBlock[], spacing = PRESETS[preset].spacing): DocumentDefinition {
  return {
    format: 2,
    kind: "document",
    data_source: "none",
    partner_role: null,
    free_fields: [],
    style: { ...PRESETS[preset], spacing },
    header: { logo: { source: "template", logo_id: logo }, title: "CONTRATO DE COMPRA E VENDA", subtitle: "Safra 2026/27" },
    footer: { company: ["name"], text: "Rio Verde, Goiás" },
    body,
    signatures: SIGNATURES,
  };
}

const measuredBody = (yard: string, tower: string): BodyBlock[] => [
  paragraph(OBJECT),
  heading("CLÁUSULA PRIMEIRA: DO OBJETO"),
  paragraph(OBJECT),
  image(yard, 40, "left"),
  paragraph(PAYMENT),
  heading("Entrega", 2),
  { type: "list", style: "numbered", align: "left", items: [{ content: text(OBJECT) }, { content: text("Umidade de até 14%.") }] },
  image(yard, 80),
  heading("CLÁUSULA SEGUNDA: DO PREÇO"),
  table(ROWS),
  paragraph(PAYMENT),
  { type: "page_break" },
  heading("CLÁUSULA TERCEIRA: DAS FOTOS"),
  image(yard, 160),
  image(yard, 40, "right"),
  heading("Armazém", 2),
  table(ROWS),
  heading("Torre", 2),
  paragraph(PAYMENT),
  image(tower, 80),
  paragraph(OBJECT),
  { type: "list", style: "bulleted", align: "left", items: [{ content: text(PAYMENT) }, { content: text("Peso conferido na balança do comprador.") }] },
  heading("Conferência", 2),
  { type: "list", style: "numbered", align: "left", items: Array.from({ length: 11 }, (_, index) => ({ content: text(`Carga ${index + 1} pesada na chegada.`) })) },
  paragraph("Rio Verde, 26 de dezembro de 2026.", "right"),
];

const contractBody = (yard: string): BodyBlock[] => [
  paragraph("VENDEDOR: João da Silva, produtor rural em Rio Verde, Goiás. COMPRADOR: Cerealista Boa Colheita, com armazém em Rio Verde, Goiás.", "justify"),
  heading("CLÁUSULA PRIMEIRA: DO OBJETO"),
  paragraph(OBJECT, "justify"),
  table(ROWS),
  heading("CLÁUSULA SEGUNDA: DA ENTREGA"),
  { type: "list", style: "numbered", align: "left", items: [{ content: text("Entrega no armazém do comprador, de fevereiro a março de 2027.") }, { content: text("Umidade de até 14% e impurezas de até 1%.") }] },
  image(yard, 80),
  heading("CLÁUSULA TERCEIRA: DO PAGAMENTO"),
  paragraph(PAYMENT, "justify"),
  paragraph("Rio Verde, 26 de dezembro de 2026.", "right"),
];

async function templateOf(session: Session, name: string, definition: DocumentDefinition): Promise<string> {
  const id = await created(session, "/printable-forms/templates", { name, kind: "document" });
  const saved = await call(session, "put", `/printable-forms/templates/${id}/draft`, { definition, row_version: 1 });
  expect(saved.status, saved.text).toBe(200);
  return id;
}

const draftOf = async (session: Session, id: string) => {
  const { data } = await call(session, "get", `/printable-forms/templates/${id}`);
  return data.draft as { row_version: number; definition: DocumentDefinition };
};

const imagesIn = async (session: Session, id: string) => (await draftOf(session, id)).definition.body.flatMap((block) => (block.type === "image" ? [[block.image_id, block.width_mm]] : []));

async function openEditor(page: Page, id: string): Promise<{ sheet: Locator; body: Locator }> {
  await page.goto(`/formularios/modelos/${id}/editar`);
  await waitForHydration(page);
  const sheet = page.locator("[data-sheet]");
  await expect(sheet).toBeVisible();
  return { sheet, body: page.getByRole("textbox", { name: "Texto do documento" }) };
}

const drawn = (sheet: Locator) => () => sheet.locator("img:not(.ProseMirror-separator)").evaluateAll((all) => all.map((each) => (each as HTMLImageElement).naturalWidth > 0));

async function issued(session: Session, id: string, file: string): Promise<void> {
  const { row_version } = await draftOf(session, id);
  const published = await call(session, "post", `/printable-forms/templates/${id}/publish`, { row_version });
  expect(published.status, published.text).toBe(200);
  const document = await created(session, "/printable-forms/issued", { request_id: randomUUID(), template_id: id, template_version: 1, free_values: {} });
  const answer = await session.request.get(`${API_URL}/printable-forms/issued/${document}/pdf`, { headers: { "X-Company-Id": session.companyId } });
  expect(answer.status()).toBe(200);
  writeFileSync(file, await answer.body());
}

test.describe("The designed editor and the real API", () => {
  test.use({ viewport: { width: 1920, height: 1080 } });

  for (const preset of ["classico", "moderno", "campo", "formal"] as const) {
    test(`shows the logo, the images, the spaces and the ends of pages of the issued PDF in the style ${preset}`, async ({ page }, info) => {
      test.setTimeout(240_000);
      const session = await owner(page);
      const [yard, tower] = [await sent(session, "Pátio", "image", await drawing(page, "yard")), await sent(session, "Torre", "image", await drawing(page, "tower"))];
      for (const shape of ["wide", "square", "tall"] as const) {
        const logo = await sent(session, `Marca ${shape}`, "logo", await drawing(page, shape));
        const bodies = { measured: measuredBody(yard, tower), ...(shape === "wide" ? { contract: contractBody(yard) } : {}), ...(preset === "campo" && shape === "wide" ? { compact: measuredBody(yard, tower) } : {}) };
        for (const [name, body] of Object.entries(bodies)) {
          const id = await templateOf(session, `Contrato ${shape} ${name}`, definitionOf(preset, logo, body, name === "compact" ? "compact" : undefined));
          const { sheet } = await openEditor(page, id);
          await page.getByRole("radio", { name: "Zoom da página: 150%" }).click();
          const pictures = 1 + body.filter((block) => block.type === "image").length;
          await expect.poll(drawn(sheet)).toEqual(Array.from({ length: pictures }, () => true));
          await expect(sheet).toContainText(/Página 1 de \d/);
          const file = info.outputPath(`${shape}-${name}.pdf`);
          await issued(session, id, file);
          const pages = pdfPages(file);
          await expect(sheet.getByText(`Página 1 de ${pages.length}`)).toBeVisible();
          const layout = await sheetLayout(sheet);
          const print = pdfParts(pages, layout.parts);
          const measures = [...measuresOf(layout.parts, print), ...footerMeasures(layout, pages)];
          writeFileSync(info.outputPath(`${shape}-${name}.json`), JSON.stringify({ measures, starts: layout.starts, print: startsOf(print), layout, pages: print }));
          const far = measures.filter((each) => Math.abs(each.page - each.print) > (each.what === "lines" ? 0 : TOLERANCE));
          expect.soft(far, `${shape} ${name}: measures in points`).toEqual([]);
          expect.soft(layout.starts, `${shape} ${name}: starts of pages`).toEqual(startsOf(print));
        }
      }
    });
  }

  test("sends an image, keeps it after a reload, and removes it and takes it back", async ({ page }) => {
    test.setTimeout(120_000);
    const session = await owner(page);
    const logo = await sent(session, "Marca", "logo", await drawing(page, "wide"));
    const file = { name: "Pátio.png", mimeType: "image/png", buffer: await drawing(page, "yard") };
    const id = await templateOf(session, "Contrato com foto", definitionOf("campo", logo, [paragraph(OBJECT)]));
    let { sheet, body } = await openEditor(page, id);
    await page.getByRole("button", { name: "Inserir", exact: true }).click();
    await page.getByRole("menuitem", { name: "Inserir imagem" }).click();
    const dialog = page.getByRole("dialog", { name: "Inserir imagem" });
    await dialog.getByLabel("Escolher arquivo").setInputFiles(file);
    await dialog.getByRole("textbox", { name: "Nome da imagem" }).fill("Pátio de silos");
    await dialog.getByRole("button", { name: "Enviar e inserir" }).click();
    const picture = body.getByRole("img", { name: "Pátio de silos" });
    await expect(picture).toBeVisible();
    await expect.poll(drawn(sheet)).toEqual([true, true]);
    const card = page.getByRole("region", { name: "Imagem" });
    await card.getByRole("button", { name: "Pequena" }).click();
    await expect.poll(() => imagesIn(session, id), { timeout: 20_000 }).toEqual([[expect.any(String), 40]]);
    const [[imageId]] = await imagesIn(session, id);

    ({ sheet, body } = await openEditor(page, id));
    await expect(body.getByRole("img", { name: "Pátio de silos" })).toBeVisible();
    await expect.poll(drawn(sheet)).toEqual([true, true]);
    await body.getByRole("img", { name: "Pátio de silos" }).click();
    await expect(card.getByRole("textbox", { name: "Largura (mm)" })).toHaveValue("40");
    await card.getByRole("button", { name: "Remover imagem do documento" }).click();
    await expect(body.getByRole("img", { name: "Pátio de silos" })).toHaveCount(0);
    await expect.poll(() => imagesIn(session, id), { timeout: 20_000 }).toEqual([]);
    await page.getByRole("toolbar", { name: "Formatação do texto" }).getByRole("button", { name: "Desfazer" }).click();
    await expect(body.getByRole("img", { name: "Pátio de silos" })).toBeVisible();
    await expect.poll(() => imagesIn(session, id), { timeout: 20_000 }).toEqual([[imageId, 40]]);
    const removed = await call(session, "delete", `/printable-forms/images/${imageId as string}`);
    expect(removed.status).toBe(409);
    expect(removed.error?.message).toBe("Esta imagem está em um modelo e não pode ser excluída.");
  });

  test("refuses an image over the size, and says when the document's images weigh too much together", async ({ page }) => {
    test.setTimeout(120_000);
    const session = await owner(page);
    const logo = await sent(session, "Marca", "logo", await drawing(page, "wide"));
    const large = noise(1_160);
    const refused = await send(session, "Grande", "image", large);
    expect(refused.status).toBe(422);
    expect(JSON.stringify(refused.body)).toContain("A imagem deve ter no máximo 5 MB.");
    const heavy: string[] = [];
    for (let count = 1; count <= 7; count += 1) heavy.push(await sent(session, `Pesada ${count}`, "image", noise(505)));
    const id = await templateOf(session, "Contrato pesado", definitionOf("campo", logo, [paragraph(OBJECT), ...heavy.slice(0, 6).map((each) => image(each, 40))]));
    const { sheet, body } = await openEditor(page, id);
    await expect.poll(drawn(sheet)).toEqual(Array.from({ length: 7 }, () => true));
    await page.getByRole("button", { name: "Inserir", exact: true }).click();
    await page.getByRole("menuitem", { name: "Inserir imagem" }).click();
    const dialog = page.getByRole("dialog", { name: "Inserir imagem" });
    await dialog.getByLabel("Escolher arquivo").setInputFiles({ name: "Grande.png", mimeType: "image/png", buffer: large });
    await expect(dialog.getByText("A imagem deve ter no máximo 5 MB.")).toBeVisible();
    await dialog.getByRole("tab", { name: "Imagens já enviadas" }).click();
    await dialog.getByRole("radio", { name: "Pesada 7" }).click();
    await dialog.getByRole("button", { name: "Usar esta imagem" }).click();
    await expect(body.getByRole("img", { name: "Pesada 7" })).toBeVisible();
    await expect(page.getByText("As imagens do documento passam do limite de 6 MB no total. Remova uma imagem ou use uma menor.").first()).toBeVisible();
  });
});
