import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";

import type { DocumentBuilderPreview, DocumentIssuePreview, IssuedForm, Template } from "../api/types";
import { CATALOG, CONTRACT_ID, ISSUED_ID, LIMITS, SVG_PAGE, TEMPLATE_ID, aFreeField, aPublishedTemplate, aSummary, aTemplate, anIssuedForm, anIssuedRow } from "../test/factories";
import { MANAGER, member, previewOf, renderForms, serveBasics, serveBuilderPreview, serveDraftSave, serveTemplate, url } from "../test/helpers";
import { DocumentIssuePage } from "./issue/document-issue-page";
import { IssuedDocumentPage } from "./issued/issued-document-page";
import { IssuedListPage } from "./issued/issued-list-page";
import { TemplatesPage } from "./templates/templates-page";
import { DocumentEditorPage } from "./workbench/document-editor-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

const ISSUER = member(["printable_form:issue", "printable_form:read", "contract:read", "partner:read"]);
const META = { total: 1, page: 1, per_page: 20 };

function envelope<T>(data: T) {
  return HttpResponse.json({ data });
}

function pageEnvelope<T>(data: T[]) {
  return HttpResponse.json({ data, meta: { total: data.length, page: 1, per_page: 20 } });
}

function serveEnvelopeBasics(template: Template, preview: DocumentBuilderPreview = previewOf()) {
  server.use(
    http.get(url("/printable-forms/limits"), () => envelope(LIMITS)),
    http.get(url("/printable-forms/document-catalog"), () => envelope(CATALOG)),
    http.get(url("/printable-forms/templates/:id"), () => envelope(template)),
    http.post(url("/printable-forms/templates/document-preview"), () => envelope(preview)),
    http.put(url("/printable-forms/templates/:id/draft"), () => envelope(template)),
  );
}

beforeAll(() => {
  const empty = () => ({ length: 0, item: () => null, [Symbol.iterator]: function* () {} }) as unknown as DOMRectList;
  Range.prototype.getClientRects = empty;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
});

beforeEach(() => {
  resetNavigation();
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("responses in the 0035.10 envelope", () => {
  it("lists the templates from { data, meta }", async () => {
    server.use(http.get(url("/printable-forms/templates"), () => pageEnvelope([aSummary()])));
    renderForms(<TemplatesPage />, { membership: MANAGER });
    expect(await screen.findByText("1 modelo")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Contrato de compra de grãos" })).toBeInTheDocument();
  });

  it("lists the issued documents from { data, meta }", async () => {
    server.use(
      http.get(url("/printable-forms/templates"), () => pageEnvelope([])),
      http.get(url("/printable-forms/issued"), () => HttpResponse.json({ data: [anIssuedRow()], meta: META })),
    );
    renderForms(<IssuedListPage />, { membership: ISSUER });
    expect(await screen.findAllByText("Nº 0001")).not.toHaveLength(0);
  });

  it("opens the editor from { data } for the limits, the catalog, the template, the preview and the draft", async () => {
    serveEnvelopeBasics(aTemplate());
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    const editor = await screen.findByRole("textbox", { name: "Texto do documento" });
    expect(within(editor).getByRole("img", { name: "Variável: Vendedor, Nome" })).toBeInTheDocument();
    expect(await screen.findByRole("img", { name: /Prévia da página 1 de 1/ })).toBeInTheDocument();
  });

  it("opens the issue screen from { data } and previews with the record label", async () => {
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    const preview: DocumentIssuePreview = { template_version: 1, pages: [SVG_PAGE], page_count: 1, too_long: false, record_label: "Contrato 004/2026 · João da Silva", missing: [], invalid: [] };
    server.use(
      http.get(url("/printable-forms/limits"), () => envelope(LIMITS)),
      http.get(url("/printable-forms/document-catalog"), () => envelope(CATALOG)),
      http.get(url("/printable-forms/templates/:id"), () => envelope(aPublishedTemplate())),
      http.get(url("/printable-forms/templates/:id/contracts"), () => pageEnvelope([])),
      http.post(url("/printable-forms/templates/:id/issue-preview"), () => envelope(preview)),
    );
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    expect(await screen.findByRole("img", { name: "Prévia da página 1 de 1 com os dados escolhidos" })).toBeInTheDocument();
    expect(await screen.findByText("Contrato 004/2026 · João da Silva")).toBeInTheDocument();
  });

  it("opens an issued document from { data }", async () => {
    server.use(http.get(url("/printable-forms/issued/:id"), () => envelope(anIssuedForm())));
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: ISSUER });
    expect(await screen.findByRole("heading", { level: 1, name: "Contrato de compra de grãos · Nº 0001" })).toBeInTheDocument();
  });
});

describe("issued document, Arquivo row", () => {
  function serveIssued(form: IssuedForm & { page_count?: number }) {
    server.use(http.get(url("/printable-forms/issued/:id"), () => envelope(form)));
  }

  it("shows PDF, the page count and the size, as the screen spec says (PDF, 3 páginas, 84 KB)", async () => {
    serveIssued({ ...anIssuedForm(), page_count: 3 });
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: ISSUER });
    await screen.findByRole("heading", { level: 1 });
    expect(screen.getByText("PDF, 3 páginas, 84 KB")).toBeInTheDocument();
  });

  it("says 1 página in the singular", async () => {
    serveIssued({ ...anIssuedForm(), page_count: 1 });
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: ISSUER });
    await screen.findByRole("heading", { level: 1 });
    expect(screen.getByText("PDF, 1 página, 84 KB")).toBeInTheDocument();
  });
});

describe("editor security and keyboard", () => {
  async function openEditor() {
    serveBasics();
    serveDraftSave(() => aTemplate());
    serveTemplate(aTemplate());
    serveBuilderPreview();
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    return screen.findByRole("textbox", { name: "Texto do documento" });
  }

  function paste(editor: HTMLElement, html: string, text = "") {
    fireEvent.paste(editor, {
      clipboardData: { types: ["text/html", "text/plain"], getData: (type: string) => (type === "text/html" ? html : text), files: [] },
    });
  }

  it("pastes a link as its text, with no anchor and no href in the editor", async () => {
    const editor = await openEditor();
    paste(editor, '<p><a href="javascript:alert(1)">clique aqui</a><img src="x" onerror="globalThis.__pwned=1"></p>', "clique aqui");
    await waitFor(() => expect(editor).toHaveTextContent("clique aqui"));
    expect(editor.querySelector("a, img:not(.ProseMirror-separator), script, iframe, [href], [onerror]")).toBeNull();
    expect((globalThis as { __pwned?: number }).__pwned).toBeUndefined();
  });

  it("keeps a pasted chip of the catalog and drops one the catalog does not know", async () => {
    const editor = await openEditor();
    const before = within(editor).getAllByRole("img", { name: "Variável: Vendedor, Nome" }).length;
    paste(editor, '<p>x<span data-variable="partner.name"></span><span data-variable="partner.password"></span><span data-free-field="f_otherxxx"></span></p>');
    await waitFor(() => expect(within(editor).getAllByRole("img", { name: "Variável: Vendedor, Nome" })).toHaveLength(before + 1));
    expect(editor.querySelector("[data-variable='partner.password'], [data-free-field='f_otherxxx']")).toBeNull();
    expect(within(editor).queryByRole("img", { name: /partner\.password|f_otherxxx/ })).not.toBeInTheDocument();
  });

  it("renders a free field label with markup as text in the chip", async () => {
    const label = '<img src=x onerror="globalThis.__pwned=3"><b>negrito</b>';
    serveBasics();
    serveDraftSave(() => aTemplate());
    const template = aTemplate();
    template.draft = template.draft ? { ...template.draft, definition: { ...template.draft.definition, free_fields: [aFreeField({ id: "f_localent", label })] } } : template.draft;
    serveTemplate(template);
    serveBuilderPreview();
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    const editor = await screen.findByRole("textbox", { name: "Texto do documento" });
    const chip = within(editor).getByRole("img", { name: `Variável: Campos livres, ${label}` });
    expect(chip.querySelector("img, b")).toBeNull();
    expect(chip).toHaveTextContent(`Campos livres › ${label}`);
    expect((globalThis as { __pwned?: number }).__pwned).toBeUndefined();
  });

  it("writes nothing to localStorage or sessionStorage while editing and autosaving", async () => {
    const local = vi.spyOn(Storage.prototype, "setItem");
    const user = userEvent.setup();
    const editor = await openEditor();
    const saves = serveDraftSave(() => aTemplate());
    expect(editor).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Inserir variável" }));
    await user.click(await screen.findByRole("option", { name: /Hoje por extenso/ }));
    await waitFor(() => expect(saves.count).toBeGreaterThan(0), { timeout: 4000 });
    expect(local).not.toHaveBeenCalled();
    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.length).toBe(0);
  });

  it("moves focus to the toolbar with Alt+F10, back to the text with Escape, and never traps Tab", async () => {
    const user = userEvent.setup();
    const editor = await openEditor();
    const toolbar = screen.getByRole("toolbar", { name: "Formatação do texto" });
    await user.click(editor);
    await user.keyboard("{Alt>}{F10}{/Alt}");
    expect(toolbar.contains(document.activeElement)).toBe(true);
    await user.keyboard("{Escape}");
    expect(editor).toHaveFocus();
    await user.tab();
    expect(editor).not.toHaveFocus();
    expect(editor.contains(document.activeElement)).toBe(false);
    await user.tab({ shift: true });
    expect(editor).toHaveFocus();
  });

  it("has no serious or critical axe violation in the editor", async () => {
    await openEditor();
    await screen.findByRole("img", { name: /Prévia da página 1 de 1/ });
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });
});

describe("issue screen", () => {
  function servePreviewCounting() {
    let calls = 0;
    server.use(
      http.post(url("/printable-forms/templates/:id/issue-preview"), () => {
        calls += 1;
        return HttpResponse.json({ data: { template_version: 1, pages: [SVG_PAGE], page_count: null, too_long: false, record_label: null, missing: [], invalid: [] } });
      }),
    );
    return () => calls;
  }

  it("calls neither the contracts nor the preview when required_permissions says the member cannot see partners", async () => {
    serveBasics();
    let contractCalls = 0;
    server.use(http.get(url("/printable-forms/templates/:id/contracts"), () => {
      contractCalls += 1;
      return HttpResponse.json({ data: [], meta: { total: 0, page: 1, per_page: 20 } });
    }));
    const previews = servePreviewCounting();
    serveTemplate(aPublishedTemplate({ required_permissions: ["contract:read", "partner:read"] }));
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: member(["printable_form:issue", "contract:read"]) });
    expect(await screen.findByRole("heading", { name: "Você não tem permissão para ver parceiros." })).toBeInTheDocument();
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
    expect(contractCalls).toBe(0);
    expect(previews()).toBe(0);
  });

  it("reads the no-permission state from required_permissions, not from the data source", async () => {
    serveBasics();
    const previews = servePreviewCounting();
    serveTemplate(aPublishedTemplate({ required_permissions: ["partner:read"] }));
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: member(["printable_form:issue", "contract:read"]) });
    expect(await screen.findByRole("heading", { name: "Você não tem permissão para ver parceiros." })).toBeInTheDocument();
    expect(previews()).toBe(0);
  });

  it("shows the pages when page_count is null, without a total that does not exist", async () => {
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveBasics();
    server.use(http.get(url("/printable-forms/templates/:id/contracts"), () => HttpResponse.json({ data: [], meta: { total: 0, page: 1, per_page: 20 } })));
    servePreviewCounting();
    serveTemplate(aPublishedTemplate());
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    expect(await screen.findByRole("img", { name: /Prévia da página 1 de 1/ })).toBeInTheDocument();
    expect(screen.queryByText(/NaN|null|undefined/)).not.toBeInTheDocument();
  });

  it("shows the preselected contract from record_label even when the picker list does not hold it", async () => {
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveBasics();
    server.use(
      http.get(url("/printable-forms/templates/:id/contracts"), () => HttpResponse.json({ data: [], meta: { total: 0, page: 1, per_page: 20 } })),
      http.post(url("/printable-forms/templates/:id/issue-preview"), () =>
        HttpResponse.json({ data: { template_version: 1, pages: [SVG_PAGE], page_count: 1, too_long: false, record_label: "Contrato 009/2026 · Ana Lima", missing: [], invalid: [] } }),
      ),
    );
    serveTemplate(aPublishedTemplate());
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    expect(await screen.findByText("Contrato 009/2026 · Ana Lima")).toBeInTheDocument();
  });

  it("has no serious or critical axe violation on the issue screen", async () => {
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveBasics();
    server.use(
      http.get(url("/printable-forms/templates/:id/contracts"), () => HttpResponse.json({ data: [], meta: { total: 0, page: 1, per_page: 20 } })),
      http.post(url("/printable-forms/templates/:id/issue-preview"), () =>
        HttpResponse.json({ data: { template_version: 1, pages: [SVG_PAGE], page_count: 1, too_long: false, record_label: "Contrato 004/2026 · João da Silva", missing: [], invalid: [] } }),
      ),
    );
    serveTemplate(aPublishedTemplate());
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    await screen.findByRole("img", { name: /Prévia da página 1/ });
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });
});

describe("issued document", () => {
  it("has no serious or critical axe violation", async () => {
    server.use(http.get(url("/printable-forms/issued/:id"), () => HttpResponse.json({ data: anIssuedForm() })));
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: ISSUER });
    await screen.findByRole("heading", { level: 1, name: /Nº 0001/ });
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });
});
