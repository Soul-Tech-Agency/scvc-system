import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";

import type { IssuedFormRow } from "../../api/types";
import { CONTRACT_ID, ISSUED_ID, TEMPLATE_ID, aPublishedTemplate, anIssuedForm, anIssuedRow } from "../../test/factories";
import { errorJson, member, recorder, renderForms, serveTemplate, serveTemplates, url } from "../../test/helpers";
import { IssuedDocumentPage } from "./issued-document-page";
import { IssuedListPage } from "./issued-list-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

const READER = member(["printable_form:read", "printable_form:issue", "contract:read"]);

function serveIssued(rows: IssuedFormRow[]) {
  const recorded = recorder();
  server.use(
    http.get(url("/printable-forms/issued"), ({ request }) => {
      recorded.queries.push(new URL(request.url).searchParams);
      return HttpResponse.json({ data: rows, meta: { total: rows.length, page: 1, per_page: 20 } });
    }),
  );
  return recorded;
}

beforeEach(() => {
  resetNavigation();
  serveTemplates([]);
});

describe("IssuedListPage", () => {
  it("lists documents and fichas with kind, data and issue date", async () => {
    serveIssued([anIssuedRow(), anIssuedRow({ id: "x2", kind: "form", number_text: "Nº 0041", record_label: null, data_source: null, duplicated_from_number_text: "Nº 0038", duplicated_from_id: "x3" })]);
    renderForms(<IssuedListPage />, { membership: READER });
    expect(await screen.findByText("2 formulários")).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Lista de formulários emitidos" });
    expect(within(table).getByRole("link", { name: "Documento Nº 0001" })).toHaveAttribute("href", `/formularios/emitidos/${ISSUED_ID}`);
    expect(within(table).getByRole("link", { name: "Ficha Nº 0041" })).toBeInTheDocument();
    expect(within(table).getByText("Contrato 004/2026 · João da Silva")).toBeInTheDocument();
    expect(within(table).getAllByText("21/12/2026 14:30")).toHaveLength(2);
    expect(within(table).getByRole("columnheader", { name: "Emitido em" })).toBeInTheDocument();
    expect(within(table).getAllByRole("link", { name: "Duplicado da Nº 0038" }).length).toBeGreaterThan(0);
  });

  it("offers Ver, Reimprimir and Baixar PDF on a document row and no Duplicar", async () => {
    const user = userEvent.setup();
    serveIssued([anIssuedRow()]);
    renderForms(<IssuedListPage />, { membership: READER });
    await user.click(await screen.findByRole("button", { name: "Ações do documento Nº 0001" }));
    expect(await screen.findByRole("menuitem", { name: "Ver" })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Reimprimir" })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Baixar PDF" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Duplicar" })).not.toBeInTheDocument();
  });

  it("sends the template and number filters from the URL", async () => {
    const recorded = serveIssued([]);
    renderForms(<IssuedListPage />, { membership: READER, searchParams: `modelo=${TEMPLATE_ID}&numero=41&busca=joao` });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    const query = recorded.queries.at(-1);
    expect(query?.get("template_id")).toBe(TEMPLATE_ID);
    expect(query?.get("number")).toBe("41");
    expect(query?.get("search")).toBe("joao");
    expect(query?.get("from")).toBeNull();
  });

  it("shows the first-use empty state, opens to an issue-only member, and forbids without either", async () => {
    serveIssued([]);
    const { unmount } = renderForms(<IssuedListPage />, { membership: READER });
    expect(await screen.findByRole("heading", { name: "Nenhum formulário emitido" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver modelos" })).toHaveAttribute("href", "/formularios/modelos");
    expect(screen.queryByText("Somente os que você emitiu.")).not.toBeInTheDocument();
    unmount();
    const issuer = renderForms(<IssuedListPage />, { membership: member(["printable_form:issue"]) });
    expect(await screen.findByRole("heading", { name: "Nenhum formulário emitido" })).toBeInTheDocument();
    expect(screen.getByText("Somente os que você emitiu.")).toBeInTheDocument();
    issuer.unmount();
    renderForms(<IssuedListPage />, { membership: member(["partner:read"]) });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Nenhum formulário emitido" })).not.toBeInTheDocument();
  });

  it("sends the period as Brasília dates and puts a refused range on the period filter", async () => {
    const recorded = recorder();
    server.use(
      http.get(url("/printable-forms/issued"), ({ request }) => {
        recorded.queries.push(new URL(request.url).searchParams);
        return HttpResponse.json(
          errorJson("invalid", "O período pode ter no máximo 366 dias.", { field: "to" }),
          { status: 422 },
        );
      }),
    );
    renderForms(<IssuedListPage />, { membership: READER, searchParams: "periodo=personalizado&de=2025-01-01&ate=2026-12-31" });
    expect(await screen.findAllByText("O período pode ter no máximo 366 dias.")).toHaveLength(1);
    const query = recorded.queries.at(-1);
    expect(query?.get("from")).toBe("2025-01-01");
    expect(query?.get("to")).toBe("2026-12-31");
    expect(screen.getByRole("button", { name: /Período/ })).toHaveAttribute("aria-invalid", "true");
  });

  it("puts a refused date on the period filter when the API names from", async () => {
    server.use(
      http.get(url("/printable-forms/issued"), () =>
        HttpResponse.json(errorJson("invalid", "Informe uma data entre 01/01/2000 e 31/12/2100.", { field: "from" }), { status: 422 }),
      ),
    );
    renderForms(<IssuedListPage />, { membership: READER, searchParams: "periodo=personalizado&de=1999-12-31&ate=2000-01-10" });
    expect(await screen.findAllByText("Informe uma data entre 01/01/2000 e 31/12/2100.")).toHaveLength(1);
    expect(screen.getByRole("button", { name: /Período/ })).toHaveAttribute("aria-invalid", "true");
  });

  it("describes a refused period once, on the Filtros button, on a phone", async () => {
    setViewportWidth(360);
    server.use(
      http.get(url("/printable-forms/issued"), () =>
        HttpResponse.json(errorJson("invalid", "O período pode ter no máximo 366 dias.", { field: "to" }), { status: 422 }),
      ),
    );
    renderForms(<IssuedListPage />, { membership: READER, searchParams: "periodo=personalizado&de=2025-01-01&ate=2026-12-31" });
    expect(await screen.findAllByText("O período pode ter no máximo 366 dias.")).toHaveLength(1);
    const filters = screen.getByRole("button", { name: /Filtros/ });
    expect(filters).toHaveAttribute("aria-invalid", "true");
    expect(filters).toHaveAccessibleDescription("O período pode ter no máximo 366 dias.");
  });

  it("shows who issued a document by name", async () => {
    serveIssued([anIssuedRow({ issued_by_name: "Maria Souza" })]);
    renderForms(<IssuedListPage />, { membership: READER });
    expect((await screen.findAllByText("Maria Souza")).length).toBeGreaterThan(0);
  });
});

describe("IssuedDocumentPage", () => {
  it("shows the success alert right after issuing, focuses Imprimir and cleans the URL", async () => {
    setLocation(`/formularios/emitidos/${ISSUED_ID}`, `emitida=1&contrato=${CONTRACT_ID}`);
    server.use(http.get(url("/printable-forms/issued/:id"), () => HttpResponse.json({ data: anIssuedForm() })));
    serveTemplate(aPublishedTemplate());
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: READER });
    expect(await screen.findByText("Documento Nº 0001 emitido.")).toBeInTheDocument();
    expect(screen.getByText("Imprima agora ou baixe o PDF. O número já é deste documento.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Imprimir" })).toHaveFocus());
    expect(screen.getByRole("link", { name: "Emitir outro documento" })).toHaveAttribute("href", `/formularios/modelos/${TEMPLATE_ID}/emitir`);
    expect(screen.getByRole("link", { name: "Voltar ao contrato" })).toHaveAttribute("href", `/comercial/contratos/${CONTRACT_ID}`);
    expect(router.replace).toHaveBeenCalledWith(`/formularios/emitidos/${ISSUED_ID}`);
  });

  it("shows the printed values, blanks as words and free fields, and Reimprimir on a later visit", async () => {
    setLocation(`/formularios/emitidos/${ISSUED_ID}`);
    server.use(http.get(url("/printable-forms/issued/:id"), () => HttpResponse.json({ data: anIssuedForm() })));
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: READER });
    expect(await screen.findByRole("heading", { level: 1, name: "Contrato de compra de grãos · Nº 0001" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Reimprimir" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Valores impressos" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 3, name: "Vendedor" })).toBeInTheDocument();
    expect(screen.getByText("João da Silva")).toBeInTheDocument();
    expect(screen.getByText("em branco no cadastro")).toBeInTheDocument();
    expect(screen.getByText("Armazém 3, Rio Verde")).toBeInTheDocument();
    expect(screen.getByText("não informado")).toBeInTheDocument();
    expect(screen.getByText("Contrato de compra")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Abrir o contrato/ })).toHaveAttribute("target", "_blank");
    expect(screen.getByText("Documentos emitidos não mudam. Se o contrato ou o cadastro mudar, emita de novo para imprimir os dados novos.")).toBeInTheDocument();
  });

  it("downloads the stored PDF", async () => {
    const user = userEvent.setup();
    setLocation(`/formularios/emitidos/${ISSUED_ID}`);
    let fetched = 0;
    server.use(
      http.get(url("/printable-forms/issued/:id"), () => HttpResponse.json({ data: anIssuedForm() })),
      http.get(url("/printable-forms/issued/:id/pdf"), () => {
        fetched += 1;
        return new Response("%PDF", {
          headers: { "Content-Type": "application/pdf", "Content-Disposition": 'attachment; filename="contrato-0001.pdf"' },
        });
      }),
    );
    URL.createObjectURL = vi.fn(() => "blob:pdf");
    URL.revokeObjectURL = vi.fn();
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: READER });
    await user.click(await screen.findByRole("button", { name: "Baixar PDF" }));
    expect(await screen.findByText("Arquivo baixado.")).toBeInTheDocument();
    expect(fetched).toBe(1);
  });

  it("says a colleague's document does not exist to an issue-only member", async () => {
    server.use(http.get(url("/printable-forms/issued/:id"), () => HttpResponse.json(errorJson("not_found", "Registro não encontrado."), { status: 404 })));
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: member(["printable_form:issue"]) });
    expect(await screen.findByRole("heading", { level: 1, name: "Este documento não existe mais." })).toBeInTheDocument();
  });

  it("says the document no longer exists on a 404", async () => {
    server.use(http.get(url("/printable-forms/issued/:id"), () => HttpResponse.json(errorJson("not_found", "Registro não encontrado."), { status: 404 })));
    renderForms(<IssuedDocumentPage id={ISSUED_ID} />, { membership: READER });
    expect(await screen.findByRole("heading", { level: 1, name: "Este documento não existe mais." })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para Formulários emitidos" })).toBeInTheDocument();
  });
});
