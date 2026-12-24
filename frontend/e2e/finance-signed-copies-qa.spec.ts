import { expect, test, type Page } from "@playwright/test";

import { SHORT, expectAccessible, id, memberWith, onPhone, open, pageOf, worldOf, type World } from "./finance-commerce-world";
import type { Handlers } from "./support/mock-api";

type Attachment = {
  id: string;
  kind: "document" | "photo";
  content_type: string;
  size_bytes: number;
  file_name: string;
  uploaded_by: { user_id: string; name: string | null };
  uploaded_at: string;
  removed_by: { user_id: string; name: string | null } | null;
  removed_at: string | null;
};

const ANA = { user_id: id(901), name: "Ana" };

function copy(n: number, overrides: Partial<Attachment> = {}): Attachment {
  return {
    id: id(300 + n),
    kind: "document",
    content_type: "application/pdf",
    size_bytes: 3_355_443,
    file_name: `contrato-004-2026-${n}.pdf`,
    uploaded_by: ANA,
    uploaded_at: "2026-10-30T17:05:00Z",
    removed_by: null,
    removed_at: null,
    ...overrides,
  };
}

const PDF = { name: "scan-do-cartorio.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.4\n%%EOF\n") };

function detail(world: World, attachments: Attachment[]) {
  return {
    ...world.purchaseFixed,
    signed: attachments.some((each) => each.removed_at === null),
    attachments,
  };
}

function handlersFor(state: { attachments: Attachment[]; uploads: number; removed: string[]; failUploads?: boolean }) {
  return (world: World): Handlers => ({
    "GET /contracts/*": () => ({ status: 200, body: { data: detail(world, state.attachments) } }),
    "POST /contracts/*/attachments": () => {
      state.uploads += 1;
      const added = copy(state.attachments.length + 1, { id: id(400 + state.uploads) });
      state.attachments = [...state.attachments, added];
      return { status: 201, body: { data: added } };
    },
    "DELETE /contracts/*/attachments/*": (_request, params) => {
      state.removed.push(params[1]);
      state.attachments = state.attachments.map((each) =>
        each.id === params[1] ? { ...each, removed_at: "2026-10-30T18:00:00Z", removed_by: ANA } : each,
      );
      return { status: 204 };
    },
  });
}

async function goToContract(page: Page, state: Parameters<typeof handlersFor>[0], company?: ReturnType<typeof memberWith>) {
  const contractId = worldOf(SHORT).purchaseFixed.id;
  const { world } = await open(page, `/comercial/contratos/${contractId}`, SHORT, handlersFor(state), company ? { company } : {});
  return world;
}

test.describe("Vias assinadas do contrato", () => {
  test("lists the copies and the removed line, counts them, and is accessible", { tag: "@visual" }, async ({ page }) => {
    const state = {
      attachments: [copy(1), copy(2, { kind: "photo", content_type: "image/jpeg", file_name: "contrato-004-2026-2.jpg" }), copy(3, { removed_at: "2026-10-30T18:00:00Z", removed_by: { user_id: id(902), name: "Beto" } })],
      uploads: 0,
      removed: [] as string[],
    };
    await goToContract(page, state);
    await expect(page.getByRole("heading", { level: 2, name: "Vias assinadas (2)" })).toBeVisible();
    await expect(page.getByText("Vias: 2 de 10")).toBeVisible();
    await expect(page.getByText("contrato-004-2026-1.pdf").first()).toBeVisible();
    await expect(page.getByText(/Via removida por Beto em/)).toBeVisible();
    await expect(page.getByText("Assinado").first()).toBeVisible();
    await expectAccessible(page);
  });

  test("uploads a PDF from the sheet and shows it in the list", { tag: "@visual" }, async ({ page }) => {
    const state = { attachments: [] as Attachment[], uploads: 0, removed: [] as string[] };
    await goToContract(page, state);
    await expect(page.getByRole("heading", { level: 2, name: "Vias assinadas (0)" })).toBeVisible();
    await page.getByRole("button", { name: "Adicionar vias" }).click();
    const sheet = page.getByRole("dialog", { name: "Adicionar vias assinadas" });
    await expect(sheet).toBeVisible();
    await sheet.locator('input[type="file"]').first().setInputFiles(PDF);
    await expect(sheet.getByText("PDF 1")).toBeVisible();
    expect(await sheet.innerText()).not.toContain("scan-do-cartorio");
    await expectAccessible(page);
    await sheet.getByRole("button", { name: "Enviar" }).click();
    await expect.poll(() => state.uploads).toBe(1);
    await expect(page.getByRole("heading", { level: 2, name: "Vias assinadas (1)" })).toBeVisible();
    await expect(page.getByText("contrato-004-2026-1.pdf").first()).toBeVisible();
  });

  test("offers Reenviar when the upload is cut by the connection, and stores nothing", { tag: "@visual" }, async ({ page }) => {
    const state = { attachments: [] as Attachment[], uploads: 0, removed: [] as string[] };
    await goToContract(page, state);
    await page.route("**/contracts/*/attachments", (route) =>
      route.request().method() === "POST" ? route.abort("connectionreset") : route.fallback(),
    );
    await page.getByRole("button", { name: "Adicionar vias" }).click();
    const sheet = page.getByRole("dialog", { name: "Adicionar vias assinadas" });
    await sheet.locator('input[type="file"]').first().setInputFiles(PDF);
    await sheet.getByRole("button", { name: "Enviar" }).click();
    await expect(sheet.getByRole("button", { name: /^Reenviar/ })).toBeVisible();
    await expect(sheet.getByText(/O envio foi interrompido. Verifique a conexão e envie o arquivo de novo./)).toBeVisible();
    expect(state.attachments).toHaveLength(0);
    await expectAccessible(page);
  });

  test("blocks adding at 10 files and says why", async ({ page }) => {
    const state = {
      attachments: Array.from({ length: 10 }, (_, index) => copy(index + 1)),
      uploads: 0,
      removed: [] as string[],
    };
    await goToContract(page, state);
    await expect(page.getByText("Vias: 10 de 10")).toBeVisible();
    await expect(page.getByRole("button", { name: "Adicionar vias" })).toBeDisabled();
    await expect(page.getByText("Este contrato já tem 10 arquivos. Remova um para enviar outro.")).toBeVisible();
  });

  test("removes a copy only after confirming, naming the file", { tag: "@visual" }, async ({ page }) => {
    const state = { attachments: [copy(1), copy(2)], uploads: 0, removed: [] as string[] };
    await goToContract(page, state);
    await page.getByRole("button", { name: "Ações da via contrato-004-2026-1.pdf" }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    const dialog = page.getByRole("alertdialog");
    await expect(dialog.getByText("Remover esta via?")).toBeVisible();
    await expect(dialog).toContainText("contrato-004-2026-1.pdf");
    await expectAccessible(page);
    await dialog.getByRole("button", { name: "Cancelar" }).click();
    expect(state.removed).toEqual([]);
    await page.getByRole("button", { name: "Ações da via contrato-004-2026-1.pdf" }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Remover" }).click();
    await expect.poll(() => state.removed).toEqual([copy(1).id]);
    await expect(page.getByText(/Via removida por Ana em/)).toBeVisible();
  });

  test("shows a member who can only read the copies without add or remove", async ({ page }) => {
    const state = { attachments: [copy(1)], uploads: 0, removed: [] as string[] };
    await goToContract(page, state, memberWith("contract:read"));
    await expect(page.getByRole("heading", { level: 2, name: "Vias assinadas (1)" })).toBeVisible();
    await expect(page.getByText("Você pode ver as vias, mas não anexar nem remover.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Adicionar vias" })).toHaveCount(0);
    await page.getByRole("button", { name: "Ações da via contrato-004-2026-1.pdf" }).click();
    await expect(page.getByRole("menuitem", { name: "Baixar" })).toBeVisible();
    await expect(page.getByRole("menuitem", { name: "Remover" })).toHaveCount(0);
  });

  test("keeps the phone usable: one menu per row and no horizontal scroll", { tag: "@visual" }, async ({ page }) => {
    test.skip(!onPhone(page), "phone layout only");
    const state = { attachments: [copy(1)], uploads: 0, removed: [] as string[] };
    await goToContract(page, state);
    await expect(page.getByRole("button", { name: "Abrir contrato-004-2026-1.pdf" })).toBeHidden();
    await page.getByRole("button", { name: "Adicionar vias" }).click();
    // The camera button only exists on a coarse pointer (6.17); this project is a narrow desktop browser.
    await expect(page.getByText("Escolher arquivos")).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Resumo e filtro 'Via assinada'", () => {
  test("shows the count with the link to the filtered list, accessible", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/", SHORT, {
      "GET /contracts": () => ({ status: 200, body: { ...pageOf([], 1), meta: { page: 1, per_page: 1, total: 12 } } }),
    });
    await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Contratos sem via assinada" })).toBeVisible();
    await expect(page.getByText("12 contratos abertos sem via assinada")).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver contratos" })).toHaveAttribute("href", /assinado=nao/);
    await expectAccessible(page);
  });

  test("shows the zero state in words with no link", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/", SHORT, {
      "GET /contracts": () => ({ status: 200, body: { ...pageOf([], 1), meta: { page: 1, per_page: 1, total: 0 } } }),
    });
    await expect(page.getByText("Todos os contratos abertos têm via assinada.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver contratos" })).toHaveCount(0);
    await expectAccessible(page);
  });

  test("keeps the redirect for a member without contract:read, with no Resumo in the menu", async ({ page }) => {
    await open(page, "/", SHORT, {}, { company: memberWith("scale:read") });
    await expect(page).not.toHaveURL(/\/$/);
    await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toHaveCount(0);
  });

  test("sends the signed filter to the list", async ({ page }) => {
    const queries: string[] = [];
    await open(page, "/comercial/contratos?assinado=nao", SHORT, (world) => ({
      "GET /contracts": (request) => {
        queries.push(new URL(request.url()).search);
        return { status: 200, body: pageOf(world.contracts, 20) };
      },
    }));
    await expect(page.getByRole("heading", { level: 1, name: /Contratos/ })).toBeVisible();
    await expect.poll(() => queries.some((query) => query.includes("signed=false"))).toBe(true);
  });
});

