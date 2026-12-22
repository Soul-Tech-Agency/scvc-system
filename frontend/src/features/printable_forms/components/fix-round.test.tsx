import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setCoarsePointer } from "@/test/match-media";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";

import { CONTRACT_ID, ISSUED_ID, TEMPLATE_ID, aDefinition, aFreeField, aPublishedTemplate, aSummary, aTemplate, anIssuedForm } from "../test/factories";
import { MANAGER, errorJson, member, renderForms, serveBasics, serveBuilderPreview, serveDraftSave, serveTemplate, serveTemplates, url } from "../test/helpers";
import { DocumentIssuePage } from "./issue/document-issue-page";
import { IssuedDocumentPage } from "./issued/issued-document-page";
import { TemplatesPage } from "./templates/templates-page";
import { DocumentEditorPage } from "./workbench/document-editor-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

const ISSUER = member(["printable_form:issue", "printable_form:read", "contract:read", "partner:read"]);

function servePdf() {
  server.use(
    http.get(url("/printable-forms/issued/:id"), () => HttpResponse.json({ data: anIssuedForm() })),
    http.get(url("/printable-forms/issued/:id/pdf"), () => new Response("%PDF", { headers: { "Content-Type": "application/pdf" } })),
  );
}

beforeEach(() => {
  resetNavigation();
  URL.createObjectURL = vi.fn(() => "blob:pdf");
  URL.revokeObjectURL = vi.fn();
});

afterEach(() => {
  setCoarsePointer(false);
  vi.restoreAllMocks();
});

describe("printing on a phone", () => {
  it("opens the tab in the click, before the fetch, and loads the PDF into it", async () => {
    const user = userEvent.setup();
    setCoarsePointer(true);
    servePdf();
    const tab = { opener: {} as unknown, location: { href: "" }, close: vi.fn() };
    const open = vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: ISSUER });
    await user.click(await screen.findByRole("button", { name: "Reimprimir" }));
    expect(open).toHaveBeenCalledWith("", "_blank");
    expect(tab.opener).toBeNull();
    await waitFor(() => expect(tab.location.href).toBe("blob:pdf"));
    expect(tab.close).not.toHaveBeenCalled();
  });

  it("says the print was blocked when the browser gives no tab, and fetches nothing", async () => {
    const user = userEvent.setup();
    setCoarsePointer(true);
    let fetched = 0;
    server.use(
      http.get(url("/printable-forms/issued/:id"), () => HttpResponse.json({ data: anIssuedForm() })),
      http.get(url("/printable-forms/issued/:id/pdf"), () => {
        fetched += 1;
        return new Response("%PDF", { headers: { "Content-Type": "application/pdf" } });
      }),
    );
    vi.spyOn(window, "open").mockReturnValue(null);
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: ISSUER });
    await user.click(await screen.findByRole("button", { name: "Reimprimir" }));
    expect(fetched).toBe(0);
  });

  it("closes the tab when the PDF is not a PDF", async () => {
    const user = userEvent.setup();
    setCoarsePointer(true);
    server.use(
      http.get(url("/printable-forms/issued/:id"), () => HttpResponse.json({ data: anIssuedForm() })),
      http.get(url("/printable-forms/issued/:id/pdf"), () => new Response("<html></html>", { headers: { "Content-Type": "text/html" } })),
    );
    const tab = { opener: {} as unknown, location: { href: "" }, close: vi.fn() };
    vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: ISSUER });
    await user.click(await screen.findByRole("button", { name: "Reimprimir" }));
    await waitFor(() => expect(tab.close).toHaveBeenCalled());
    expect(tab.location.href).toBe("");
  });
});

describe("issued document", () => {
  it("disables Emitir outro documento with its reason when the template was archived", async () => {
    setLocation(`/formularios/emitidos/${ISSUED_ID}`, "emitida=1");
    servePdf();
    serveTemplate(aPublishedTemplate({ archived: true }));
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: ISSUER });
    expect(await screen.findByText("Este modelo está arquivado. Reative-o para emitir.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Emitir outro documento" })).not.toBeInTheDocument();
    expect(screen.getByText("Emitir outro documento")).toHaveAttribute("aria-disabled", "true");
  });

  it("ignores a contrato parameter that is not an id", async () => {
    setLocation(`/formularios/emitidos/${ISSUED_ID}`, "emitida=1&contrato=javascript:alert(1)");
    servePdf();
    serveTemplate(aPublishedTemplate());
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: ISSUER });
    expect(await screen.findByText("Documento Nº 0001 emitido.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Voltar ao contrato" })).not.toBeInTheDocument();
  });
});

describe("leaving with unsaved work", () => {
  it("asks before discarding typed free fields on the issue screen", async () => {
    const user = userEvent.setup();
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveBasics();
    serveTemplate(aPublishedTemplate({ published: { number: 1, layout_revision: 1, definition: aDefinition({ free_fields: [aFreeField()] }) } }));
    server.use(
      http.get(url("/printable-forms/templates/:id/contracts"), () => HttpResponse.json({ data: [], meta: { total: 0, page: 1, per_page: 20 } })),
      http.post(url("/printable-forms/templates/:id/issue-preview"), () =>
        HttpResponse.json({ data: { template_version: 1, pages: [], page_count: 1, too_long: false, record_label: null, missing: [], invalid: [] } }),
      ),
    );
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    await user.type(await screen.findByRole("textbox", { name: "Local de entrega" }), "Armazém");
    await user.click(screen.getAllByRole("link", { name: "Cancelar" })[0]);
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar o que você preencheu?" });
    expect(within(dialog).getByText("O que você digitou será perdido.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/formularios/modelos"));
  });

  it("asks Sair sem salvar? in the editor when the last save failed", async () => {
    const user = userEvent.setup();
    serveBasics();
    serveTemplate(aTemplate());
    serveBuilderPreview();
    serveDraftSave(() => HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 }));
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    await screen.findByRole("textbox", { name: "Texto do documento" });
    await user.click(screen.getByRole("button", { name: "Inserir variável" }));
    await user.click(await screen.findByRole("option", { name: /Hoje por extenso/ }));
    await screen.findByText("Não salvo", {}, { timeout: 8000 });
    await user.click(screen.getAllByRole("link", { name: "Modelos" })[0]);
    const dialog = await screen.findByRole("alertdialog", { name: "Sair sem salvar?" });
    await user.click(within(dialog).getByRole("button", { name: "Continuar editando" }));
    expect(router.push).not.toHaveBeenCalled();
  });
});

describe("previews and permissions", () => {
  it("waits after a 429 instead of calling again at the next change", async () => {
    const user = userEvent.setup();
    serveBasics();
    serveTemplate(aTemplate());
    serveDraftSave(() => aTemplate());
    const previews = serveBuilderPreview(() => HttpResponse.json(errorJson("too_many_requests", "Muitas tentativas. Tente novamente mais tarde."), { status: 429 }));
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    expect(await screen.findByText("Muitas tentativas. Tente novamente mais tarde.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Inserir variável" }));
    await user.click(await screen.findByRole("option", { name: /Hoje por extenso/ }));
    await new Promise((resolve) => setTimeout(resolve, 900));
    expect(previews.count).toBe(1);
    expect(screen.getByText("Muitas tentativas. Tente novamente mais tarde.")).toBeInTheDocument();
  });

  it("shows the partners state when the contract list answers 403", async () => {
    serveBasics();
    serveTemplate(aPublishedTemplate({ required_permissions: ["contract:read"] }));
    server.use(
      http.get(url("/printable-forms/templates/:id/contracts"), () => HttpResponse.json(errorJson("forbidden", "Você não tem permissão para ver parceiros."), { status: 403 })),
    );
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: member(["printable_form:issue", "contract:read"]) });
    expect(await screen.findByRole("heading", { name: "Você não tem permissão para ver parceiros." })).toBeInTheDocument();
  });

  it("focuses the row's Emitir documento after publishing", async () => {
    serveTemplates([aSummary()]);
    renderForms(<TemplatesPage />, { membership: member(["printable_form_template:manage", "printable_form:issue", "printable_form:read"]), searchParams: `publicado=${TEMPLATE_ID}` });
    const button = (await screen.findAllByRole("link", { name: "Emitir documento Contrato de compra de grãos" }))[0];
    await waitFor(() => expect(document.activeElement?.getAttribute("data-issue-for")).toBe(TEMPLATE_ID));
    expect(button).toBeInTheDocument();
  });
});

describe("contract picker", () => {
  it("loads the next 20 contracts with Mostrar mais", async () => {
    const user = userEvent.setup();
    serveBasics();
    serveTemplate(aPublishedTemplate({ published: { number: 1, layout_revision: 1, definition: aDefinition({ free_fields: [] }) } }));
    const pick = (index: number) => ({
      id: `0193a000-0000-7000-8000-${String(index).padStart(12, "0")}`,
      number: `${String(index).padStart(3, "0")}/2026`,
      partner_name: "João da Silva",
      product_name: "Soja",
      harvest_name: "2026/27",
      quantity_grams: 60000000,
      quantity_text: "1.000,00 sc",
      closed: false,
      created_at: "2026-12-05T10:00:00-03:00",
    });
    server.use(
      http.get(url("/printable-forms/templates/:id/contracts"), ({ request }) => {
        const page = Number(new URL(request.url).searchParams.get("page") ?? "1");
        const items = Array.from({ length: page === 1 ? 20 : 5 }, (_, index) => pick((page - 1) * 20 + index + 1));
        return HttpResponse.json({ data: items, meta: { total: 25, page, per_page: 20 } });
      }),
    );
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    await user.click(await screen.findByRole("combobox", { name: /Escolha o contrato/ }));
    await user.click(await screen.findByRole("button", { name: "Mostrar mais" }));
    expect(await screen.findByRole("option", { name: /025\/2026/ })).toBeInTheDocument();
  });
});

describe("preselected contract", () => {
  it("shows a fallback label instead of loading forever when the issue preview fails", async () => {
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveBasics();
    serveTemplate(aPublishedTemplate({ published: { number: 1, layout_revision: 1, definition: aDefinition({ free_fields: [] }) } }));
    server.use(
      http.post(url("/printable-forms/templates/:id/issue-preview"), () => HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 })),
    );
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    expect(await screen.findByText("Contrato escolhido")).toBeInTheDocument();
  });
});
