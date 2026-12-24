import { screen, waitFor, within } from "@testing-library/react";
import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { visibleNavigation } from "@/lib/navigation";
import { extraPermission, lockedCodes, permissionLabel } from "@/lib/permissions";

import { CONTRACT_ID, ISSUED_ID, SVG_PAGE, TEMPLATE_ID, aDefinition, aFreeField, aPublishedTemplate, aSummary, anIssuedForm, anIssuedRow } from "../test/factories";
import { errorJson, member, renderForms, serveBasics, serveTemplate, serveTemplates, url } from "../test/helpers";
import { DocumentIssuePage } from "./issue/document-issue-page";
import { IssuedDocumentPage } from "./issued/issued-document-page";
import { IssuedListPage } from "./issued/issued-list-page";
import { TemplatesPage } from "./templates/templates-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

const ISSUE_ONLY = member(["printable_form:issue"]);
const READER = member(["printable_form:read", "printable_form:issue"]);

function serveIssued(rows = [anIssuedRow()], recorded: URLSearchParams[] = []) {
  server.use(
    http.get(url("/printable-forms/issued"), ({ request }) => {
      recorded.push(new URL(request.url).searchParams);
      return HttpResponse.json({ data: rows, meta: { total: rows.length, page: 1, per_page: 20 } });
    }),
  );
  return recorded;
}

beforeEach(() => resetNavigation());

describe("issue without read (decision of 2026-12-22)", () => {
  it("draws Modelos and Formulários emitidos for a member with only issue, and no Fichas group for none", () => {
    const only = visibleNavigation("grain_merchant", ISSUE_ONLY).find((section) => section.id === "printable_forms");
    expect(only?.items.map((item) => item.label)).toEqual(["Modelos", "Formulários emitidos"]);
    expect(visibleNavigation("grain_merchant", member(["contract:read"])).some((section) => section.id === "printable_forms")).toBe(false);
  });

  it("lists the usable templates to an issue-only member with no manage action", async () => {
    serveTemplates([aSummary()]);
    renderForms(<TemplatesPage />, { membership: ISSUE_ONLY });
    expect(await screen.findByRole("link", { name: "Contrato de compra de grãos" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Novo modelo/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Novo modelo/ })).not.toBeInTheDocument();
  });

  it("shows the own-only hint under the count to an issue-only member and never to a reader", async () => {
    serveIssued();
    const { unmount } = renderForms(<IssuedListPage />, { membership: ISSUE_ONLY });
    expect(await screen.findByText("1 formulário")).toBeInTheDocument();
    expect(screen.getByText("Somente os que você emitiu.")).toBeInTheDocument();
    unmount();
    serveIssued();
    renderForms(<IssuedListPage />, { membership: READER });
    expect(await screen.findByText("1 formulário")).toBeInTheDocument();
    expect(screen.queryByText("Somente os que você emitiu.")).not.toBeInTheDocument();
  });

  it("keeps the first-use empty state with Ver modelos for an issue-only member", async () => {
    serveIssued([]);
    serveTemplates([]);
    renderForms(<IssuedListPage />, { membership: ISSUE_ONLY });
    expect(await screen.findByRole("heading", { name: "Nenhum formulário emitido" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver modelos" })).toBeInTheDocument();
  });

  it("opens the issued document right after issuing for an issue-only member", async () => {
    setLocation(`/formularios/emitidos/${ISSUED_ID}`, `emitida=1&contrato=${CONTRACT_ID}`);
    serveTemplate(aPublishedTemplate());
    server.use(http.get(url("/printable-forms/issued/:id"), () => HttpResponse.json({ data: anIssuedForm() })));
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: ISSUE_ONLY });
    expect(await screen.findByText("Documento Nº 0001 emitido.")).toBeInTheDocument();
  });

  it("does not hint that a colleague's document exists when the API answers 404", async () => {
    server.use(http.get(url("/printable-forms/issued/:id"), () => HttpResponse.json(errorJson("not_found", "Registro não encontrado."), { status: 404 })));
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: ISSUE_ONLY });
    expect(await screen.findByRole("heading", { level: 1, name: "Este documento não existe mais." })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para Formulários emitidos" })).toBeInTheDocument();
    expect(screen.queryByText(/outra pessoa|colega|permiss/i)).not.toBeInTheDocument();
  });

  it("describes Preencher e emitir as in the decision and locks nothing with it", () => {
    expect(extraPermission("printable_form:issue")?.description).toBe("Emitir fichas e documentos e ver só os que você emitiu");
    expect(permissionLabel("printable_form:issue")).toBe("Preencher e emitir");
    expect(lockedCodes({}, ["printable_form:issue"]).size).toBe(0);
  });
});

describe("issued list restored columns and period", () => {
  it("shows who issued by name and a dash when the name is null", async () => {
    serveIssued([anIssuedRow({ issued_by_name: "Maria Souza" }), anIssuedRow({ id: "0193a000-0000-7000-8000-000000000502", number: 2, number_text: "Nº 0002", issued_by_name: null })]);
    renderForms(<IssuedListPage />, { membership: READER });
    const table = await screen.findByRole("table", { name: "Lista de formulários emitidos" });
    expect(within(table).getAllByText("Maria Souza").length).toBeGreaterThan(0);
    const rows = within(table).getAllByRole("row");
    expect(within(rows[2]).getAllByText("—").length).toBeGreaterThan(0);
  });

  it("sends the period as dates from the URL and shows the API's message on the field", async () => {
    const queries: URLSearchParams[] = [];
    server.use(
      http.get(url("/printable-forms/issued"), ({ request }) => {
        queries.push(new URL(request.url).searchParams);
        return HttpResponse.json(
          { error: { code: "invalid", message: "Informe uma data entre 01/01/2000 e 31/12/2100.", field: "from" } },
          { status: 422 },
        );
      }),
    );
    serveTemplates([]);
    renderForms(<IssuedListPage />, { membership: READER, searchParams: "periodo=personalizado&de=1999-01-01&ate=2026-12-31" });
    await waitFor(() => expect(queries.length).toBeGreaterThan(0));
    expect(queries[0].get("from")).toBe("1999-01-01");
    expect(queries[0].get("to")).toBe("2026-12-31");
    expect((await screen.findAllByText("Informe uma data entre 01/01/2000 e 31/12/2100.")).length).toBeGreaterThan(0);
  });
});

describe("issue preview refresh and the chosen contract", () => {
  function serveScreen(previewAnswer: () => Response) {
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveBasics();
    serveTemplate(aPublishedTemplate({ published: { number: 1, layout_revision: 1, definition: aDefinition({ free_fields: [aFreeField()] }) } }));
    server.use(
      http.get(url("/printable-forms/templates/:id/contracts"), () => HttpResponse.json({ data: [], meta: { total: 0, page: 1, per_page: 20 } })),
      http.post(url("/printable-forms/templates/:id/issue-preview"), () => previewAnswer()),
    );
  }

  it("has no Atualizar a prévia button while the preview is fine", async () => {
    serveScreen(() =>
      HttpResponse.json({ data: { template_version: 1, pages: [SVG_PAGE], page_count: 1, too_long: false, record_label: "Contrato 004/2026 · João da Silva", missing: [], invalid: [] } }),
    );
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: member(["printable_form:issue", "contract:read", "partner:read"]) });
    expect(await screen.findByRole("img", { name: /Prévia da página 1/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Atualizar a prévia" })).not.toBeInTheDocument();
  });

  it("offers Atualizar a prévia inside the notice line when the preview fails, and reads Contrato escolhido", async () => {
    serveScreen(() => HttpResponse.json(errorJson("internal", "Algo deu errado. Tente novamente."), { status: 500 }));
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: member(["printable_form:issue", "contract:read", "partner:read"]) });
    expect(await screen.findByRole("button", { name: "Atualizar a prévia" })).toBeInTheDocument();
    expect(document.querySelector("p[role=alert], p[role=status]")).not.toBeNull();
    expect(screen.getAllByRole("button", { name: "Atualizar a prévia" })).toHaveLength(1);
    expect(await screen.findByText("Contrato escolhido")).toBeInTheDocument();
  });
});
