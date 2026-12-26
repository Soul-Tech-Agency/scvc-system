import { createHash } from "node:crypto";

import { expect, test, type Locator, type Page } from "@playwright/test";

import { TITLE_ID, aSettlement, aTitle, anAccount } from "@/features/finance/test/factories";
import type { UploadOpenInput, UploadPurpose, UploadSession } from "@/lib/api/upload-paths";
import { aDocument } from "@/test/finance-documents/factories";

import { SHORT, errorBody, expectAccessible, id, open, pageOf, worldOf, type World } from "./finance-commerce-world";
import { API_URL, type Handlers } from "./support/mock-api";

const PART_SIZE = 1_048_576;
const PURPOSES: UploadPurpose[] = [
  "finance_document",
  "finance_document_replace",
  "finance_contract_attachment",
  "finance_partner_contract_attachment",
  "finance_service_contract_attachment",
  "payroll_run_document",
];
const FILE_NAME = "contrato-assinado.pdf";
const NAME = "PDF 1";
const REFUSED = "Envie um arquivo PDF, JPG, PNG ou WebP.";

type Session = UploadSession & { sha256: string };

type UploadsState = {
  sessions: Map<string, Session>;
  opened: UploadOpenInput[];
  stored: string[];
  canceled: string[];
  records: string[];
  drops: (part: number) => boolean;
  refuses: boolean;
  hold: Promise<void> | null;
};

function uploadsState(): UploadsState {
  return {
    sessions: new Map(),
    opened: [],
    stored: [],
    canceled: [],
    records: [],
    drops: () => false,
    refuses: false,
    hold: null,
  };
}

function gate() {
  let release = () => {};
  const wait = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { wait, release };
}

function pdf(parts: number, name = FILE_NAME) {
  const buffer = Buffer.alloc(parts * PART_SIZE, " ");
  buffer.write("%PDF-1.4\n");
  return { name, mimeType: "application/pdf", buffer };
}

function viewOf(session: Session): UploadSession {
  const { id: uploadId, purpose, size_bytes, part_size, parts_total, received, state, expires_at } = session;
  return { id: uploadId, purpose, size_bytes, part_size, parts_total, received, state, expires_at };
}

function uploadHandlers(state: UploadsState): Handlers {
  return {
    "POST /uploads": (request) => {
      const input = request.postDataJSON() as UploadOpenInput;
      state.opened.push(input);
      const known = [...state.sessions.values()].find(
        (each) => each.sha256 === input.sha256 && (each.state === "open" || each.state === "complete"),
      );
      if (known) return { status: 200, body: { data: viewOf(known) } };
      const session: Session = {
        id: id(700 + state.sessions.size),
        purpose: input.purpose,
        size_bytes: input.size_bytes,
        part_size: PART_SIZE,
        parts_total: Math.ceil(input.size_bytes / PART_SIZE),
        received: [],
        state: "open",
        expires_at: "2026-11-27T17:30:00Z",
        sha256: input.sha256,
      };
      state.sessions.set(session.id, session);
      return { status: 201, body: { data: viewOf(session) } };
    },
    "PUT /uploads/*/parts/*": async (request, [uploadId, number]) => {
      const part = Number(number);
      const session = state.sessions.get(uploadId);
      if (!session) return { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
      if (state.refuses) {
        session.state = "failed";
        return { status: 422, body: errorBody("invalid", REFUSED, "file") };
      }
      if (part > 1) await state.hold;
      const digest = createHash("sha256").update(request.postDataBuffer() ?? "").digest("hex");
      if (request.headers()["part-sha256"] !== digest) {
        return { status: 422, body: errorBody("invalid", "Parte inválida.", "part") };
      }
      state.stored.push(`${uploadId}/${part}`);
      session.received = [...new Set([...session.received, part])].sort((a, b) => a - b);
      session.state = session.received.length === session.parts_total ? "complete" : "open";
      return {
        status: 200,
        body: { data: { received: session.received, state: session.state, expires_at: session.expires_at } },
      };
    },
    "DELETE /uploads/*": (_request, [uploadId]) => {
      state.canceled.push(uploadId);
      const session = state.sessions.get(uploadId);
      if (session) session.state = "canceled";
      return { status: 204 };
    },
  };
}

async function release(page: Page): Promise<void> {
  await page.addInitScript((purposes) => {
    const has = Set.prototype.has;
    Set.prototype.has = function (this: Set<unknown>, value: unknown) {
      return (typeof value === "string" && purposes.includes(value)) || has.call(this, value);
    };
  }, PURPOSES as string[]);
}

async function openPage(page: Page, path: string, state: UploadsState, extra: (world: World) => Handlers) {
  await release(page);
  await open(page, path, SHORT, (world) => ({ ...uploadHandlers(state), ...extra(world) }));
  await page.route(`${API_URL}/uploads/*/parts/*`, async (route) => {
    const part = Number(new URL(route.request().url()).pathname.split("/").at(-1));
    if (route.request().method() === "PUT" && state.drops(part)) await route.abort("connectionreset");
    else await route.fallback();
  });
}

function sheetOf(page: Page): Locator {
  return page.getByRole("dialog", { name: "Adicionar vias assinadas" });
}

async function choose(page: Page, file: ReturnType<typeof pdf>): Promise<Locator> {
  await page.getByRole("button", { name: "Adicionar vias" }).first().click();
  const sheet = sheetOf(page);
  await sheet.locator("input[type=file]").last().setInputFiles(file);
  await sheet.getByRole("button", { name: "Enviar", exact: true }).click();
  return sheet;
}

async function openContract(page: Page, state: UploadsState): Promise<void> {
  await openPage(page, `/comercial/contratos/${worldOf(SHORT).purchaseFixed.id}`, state, (world) => ({
    "GET /contracts/*": () => ({ status: 200, body: { data: { ...world.purchaseFixed, attachments: [] } } }),
    "POST /contracts/*/attachments": (request) => {
      state.records.push(request.postData() ?? "");
      return { status: 201, body: { data: { id: id(800) } } };
    },
  }));
}

test.describe("Envio de arquivo em partes", () => {
  test.setTimeout(120_000);

  test("sends the parts, shows the percentage and records only the upload", { tag: "@visual" }, async ({ page }) => {
    const state = uploadsState();
    const rest = gate();
    state.hold = rest.wait;
    await openContract(page, state);
    const sheet = await choose(page, pdf(4));

    await expect(sheet.getByText("Enviando… 25%")).toBeVisible();
    await expect(sheet.getByText("Aguarde o envio terminar.")).toBeVisible();
    await expectAccessible(page);

    rest.release();
    await expect(sheet).toBeHidden();
    const [uploadId] = [...state.sessions.keys()];
    expect(state.opened.map((each) => each.purpose)).toEqual(["finance_contract_attachment"]);
    expect([...state.stored].sort()).toEqual([1, 2, 3, 4].map((part) => `${uploadId}/${part}`));
    expect(state.records).toHaveLength(1);
    expect(state.records[0]).toContain('name="upload_id"');
    expect(state.records[0]).toContain(uploadId);
    expect(state.records[0]).not.toContain('name="file"');
  });

  test("keeps what was sent when the connection drops and continues with Tentar de novo", { tag: "@visual" }, async ({ page }) => {
    const state = uploadsState();
    state.drops = (part) => part > 1;
    await openContract(page, state);
    const sheet = await choose(page, pdf(4));

    await expect(sheet.getByText(/Tentando de novo \(\d de 3\)…/)).toBeVisible();
    await expect(sheet.getByText("Envio interrompido em 25%.").first()).toBeVisible({ timeout: 30_000 });
    await expectAccessible(page);

    state.drops = () => false;
    await sheet.getByRole("button", { name: `Tentar de novo o envio de ${NAME}` }).click();
    await expect(sheet).toBeHidden();
    expect(state.sessions.size).toBe(1);
    expect(state.stored.filter((each) => each.endsWith("/1"))).toHaveLength(1);
    expect(state.stored).toHaveLength(4);
    expect(state.records).toHaveLength(1);
  });

  test("continues from where it stopped when the same file is chosen after a reload", async ({ page }) => {
    const state = uploadsState();
    state.drops = (part) => part > 1;
    await openContract(page, state);
    await expect((await choose(page, pdf(4))).getByText("Envio interrompido em 25%.").first()).toBeVisible({ timeout: 30_000 });

    await page.reload();
    state.drops = () => false;
    const rest = gate();
    state.hold = rest.wait;
    const sheet = await choose(page, pdf(4));
    await expect(sheet.getByText(`Continuando o envio de ${NAME} de onde parou (25%).`).first()).toBeVisible();
    await expectAccessible(page);

    rest.release();
    await expect(sheet).toBeHidden();
    expect(state.sessions.size).toBe(1);
    expect(state.stored).toHaveLength(4);
    expect(state.records).toHaveLength(1);
  });

  test("waits without internet and continues by itself when it comes back", async ({ page, context }) => {
    const state = uploadsState();
    const rest = gate();
    state.hold = rest.wait;
    await openContract(page, state);
    const sheet = await choose(page, pdf(4));
    await expect(sheet.getByText("Enviando… 25%")).toBeVisible();

    state.drops = (part) => part > 1;
    await context.setOffline(true);
    rest.release();
    await expect(sheet.getByText("Sem internet. O envio continua quando a conexão voltar.").first()).toBeVisible();
    await expectAccessible(page);

    state.drops = () => false;
    await context.setOffline(false);
    await expect(sheet).toBeHidden();
    expect(state.sessions.size).toBe(1);
    expect(state.records).toHaveLength(1);
  });

  test("asks before canceling, discards what was sent and records nothing", { tag: "@visual" }, async ({ page }) => {
    const state = uploadsState();
    state.drops = (part) => part > 2;
    await openContract(page, state);
    const sheet = await choose(page, pdf(4));
    await expect(sheet.getByText("Envio interrompido em 50%.").first()).toBeVisible({ timeout: 30_000 });

    await sheet.getByRole("button", { name: `Cancelar envio de ${NAME}` }).click();
    const question = page.getByRole("alertdialog", { name: "Cancelar o envio?" });
    await expect(question).toBeVisible();
    await expectAccessible(page);
    await question.getByRole("button", { name: "Cancelar envio" }).click();

    await expect(sheet.getByRole("list", { name: "Arquivos escolhidos" })).toHaveCount(0);
    await expect.poll(() => state.canceled).toEqual([...state.sessions.keys()]);
    expect(state.records).toEqual([]);
    await expectAccessible(page);
  });

  test("does not continue by itself while it asks about leaving", async ({ page }) => {
    const state = uploadsState();
    state.drops = (part) => part > 1;
    await openContract(page, state);
    const sheet = await choose(page, pdf(4));
    await expect(sheet.getByText("Envio interrompido em 25%.").first()).toBeVisible({ timeout: 30_000 });
    await sheet.getByRole("button", { name: "Cancelar", exact: true }).click();
    const question = page.getByRole("alertdialog", { name: "Sair sem terminar o envio?" });
    await expect(question).toBeVisible();
    await expectAccessible(page);

    state.drops = () => false;
    await page.evaluate(() => window.dispatchEvent(new Event("online")));
    await page.waitForTimeout(1_000);
    expect(state.opened).toHaveLength(1);
    expect(state.records).toEqual([]);

    await question.getByRole("button", { name: "Voltar" }).click();
    await expect.poll(() => state.records.length).toBe(1);
    await expect(sheet).toBeHidden();
    expect(state.sessions.size).toBe(1);
  });

  test("shows why the file was refused and does not try it again", { tag: "@visual" }, async ({ page }) => {
    const state = uploadsState();
    state.refuses = true;
    await openContract(page, state);
    const sheet = await choose(page, pdf(4));

    await expect(sheet.getByText(REFUSED).first()).toBeVisible();
    await expect(sheet.getByRole("button", { name: `Tentar de novo o envio de ${NAME}` })).toHaveCount(0);
    expect(state.opened).toHaveLength(1);
    expect(state.stored).toEqual([]);
    expect(state.records).toEqual([]);
    await expectAccessible(page);
  });

  test("cancels the receipt without undoing the baixa", { tag: "@visual" }, async ({ page }) => {
    const state = uploadsState();
    const rest = gate();
    state.hold = rest.wait;
    let settlements = 0;
    await openPage(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, state, () => ({
      "GET /titles/*": () => ({ status: 200, body: { data: aTitle() } }),
      "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
      "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
      "POST /settlements": () => {
        settlements += 1;
        return { status: 201, body: { data: aSettlement() } };
      },
      "POST /documents": (request) => {
        state.records.push(request.postData() ?? "");
        return { status: 201, body: { data: aDocument({ id: "new" }) } };
      },
    }));
    await page.getByRole("button", { name: "Dar baixa", exact: true }).first().click();
    const form = page.getByRole("dialog", { name: /Dar baixa em/ });
    await form.getByRole("button", { name: /Comprovante \(opcional\)/ }).click();
    await form.locator("input[type=file]").setInputFiles(pdf(4, "pix.pdf"));
    await form.getByRole("button", { name: "Dar baixa", exact: true }).click();

    const dialog = page.getByRole("dialog", { name: "Baixa registrada" });
    await expect(dialog.getByText("Enviando… 25%")).toBeVisible();
    await expectAccessible(page);
    await dialog.getByRole("button", { name: "Cancelar envio de pix.pdf" }).click();

    await expect(dialog.getByText("O comprovante não foi enviado.")).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Tentar enviar de novo" })).toBeVisible();
    await expectAccessible(page);
    await dialog.getByRole("button", { name: "Fechar sem o comprovante" }).click();
    await expect(dialog).toBeHidden();
    rest.release();
    expect(settlements).toBe(1);
    await expect.poll(() => state.canceled).toHaveLength(1);
    expect(state.records).toEqual([]);
  });

  test("sends a receipt in parts with the value typed over the filled one", async ({ page }) => {
    const state = uploadsState();
    let sent: { amount?: number } = {};
    await openPage(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, state, () => ({
      "GET /titles/*": () => ({ status: 200, body: { data: aTitle() } }),
      "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
      "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
      "POST /settlements": (request) => {
        sent = request.postDataJSON() as { amount?: number };
        return { status: 201, body: { data: aSettlement() } };
      },
      "POST /documents": (request) => {
        state.records.push(request.postData() ?? "");
        return { status: 201, body: { data: aDocument({ id: "new" }) } };
      },
    }));
    await page.getByRole("button", { name: "Dar baixa", exact: true }).first().click();
    const form = page.getByRole("dialog", { name: /Dar baixa em/ });
    await form.getByRole("button", { name: /Comprovante \(opcional\)/ }).click();
    await form.locator("input[type=file]").setInputFiles(pdf(2, "pix.pdf"));
    const value = form.getByRole("textbox", { name: "Valor pago" });
    await expect(value).not.toHaveValue("");
    await value.click();
    await page.keyboard.type("12345");
    await expect(value).toHaveValue("123,45");
    await form.getByRole("button", { name: "Dar baixa", exact: true }).click();

    await expect.poll(() => state.records).toHaveLength(1);
    expect(sent.amount).toBe(12_345);
    expect(state.stored).toHaveLength(2);
  });
});
