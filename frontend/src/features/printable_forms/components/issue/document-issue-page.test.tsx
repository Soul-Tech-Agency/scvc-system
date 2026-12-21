import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";

import type { DocumentIssuePreview, IssueBody } from "../../api/types";
import { CONTRACT_ID, ISSUED_ID, SVG_PAGE, TEMPLATE_ID, aDefinition, aFreeField, aPublishedTemplate, anIssuedForm } from "../../test/factories";
import { errorJson, member, recorder, renderForms, serveBasics, serveTemplate, url } from "../../test/helpers";
import { DocumentIssuePage } from "./document-issue-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

const ISSUER = member(["printable_form:issue", "printable_form:read", "contract:read", "partner:read"]);

function issuePreview(overrides: Partial<DocumentIssuePreview> = {}): DocumentIssuePreview {
  return { template_version: 1, pages: [SVG_PAGE], page_count: 1, too_long: false, record_label: "Contrato 004/2026 · João da Silva", missing: [], invalid: [], ...overrides };
}

function servePreview(answer: () => Response | DocumentIssuePreview = () => issuePreview()) {
  const recorded = recorder();
  server.use(
    http.post(url("/printable-forms/templates/:id/issue-preview"), async ({ request }) => {
      recorded.bodies.push(await request.json());
      recorded.count += 1;
      const value = answer();
      return value instanceof Response ? value : HttpResponse.json(value);
    }),
  );
  return recorded;
}

function serveContracts() {
  server.use(
    http.get(url("/printable-forms/templates/:id/contracts"), () =>
      HttpResponse.json({
        items: [
          {
            id: CONTRACT_ID,
            number: "004/2026",
            partner_name: "João da Silva",
            product_name: "Soja",
            harvest_name: "2026/27",
            quantity_grams: 60000000,
            quantity_text: "1.000,00 sc",
            status: "open",
            created_at: "2026-12-05T10:00:00-03:00",
          },
          {
            id: "0193a000-0000-7000-8000-000000000302",
            number: null,
            partner_name: "Ana Lima",
            product_name: "Milho",
            harvest_name: "2026",
            quantity_grams: 30000000,
            quantity_text: "500,00 sc",
            status: "closed",
            created_at: "2026-11-05T10:00:00-03:00",
          },
        ],
        total: 2,
        page: 1,
        per_page: 20,
      }),
    ),
  );
}

const TWO_FIELDS = aDefinition({
  free_fields: [aFreeField({ required: true }), { id: "f_precosac", label: "Preço", type: "money", required: false }, { id: "f_qtdsacas", label: "Quantidade", type: "number", decimals: 1, required: false }],
});

beforeEach(() => {
  resetNavigation();
  serveBasics();
  serveContracts();
});

describe("DocumentIssuePage", () => {
  it("asks for the contract first and shows no pages until one is chosen", async () => {
    serveTemplate(aPublishedTemplate({ published: { number: 1, layout_revision: 1, definition: TWO_FIELDS } }));
    serveContracts();
    const previews = servePreview();
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    expect(await screen.findByRole("heading", { level: 1, name: "Contrato de compra de grãos" })).toBeInTheDocument();
    expect(screen.getByText("Versão 1 · Nº ____ (o número sai ao emitir)")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Contrato" })).toBeInTheDocument();
    expect(screen.getByText("Escolha o contrato para ver as páginas.")).toBeInTheDocument();
    expect(screen.getByText("Local de entrega")).toBeInTheDocument();
    expect(screen.getAllByText("(obrigatório)", { exact: false }).length).toBeGreaterThan(0);
    expect(previews.count).toBe(0);
  });

  it("preselects the contract from the URL, shows its label, the pages and the blanks", async () => {
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveTemplate(aPublishedTemplate());
    serveContracts();
    const previews = servePreview(() => issuePreview({ missing: ["Vendedor › Inscrição estadual", "Contrato › Número"] }));
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    expect(await screen.findByRole("img", { name: "Prévia da página 1 de 1 com os dados escolhidos" })).toBeInTheDocument();
    expect((previews.bodies[0] as { record_id: string }).record_id).toBe(CONTRACT_ID);
    const blanks = screen.getByText("Em branco no cadastro").closest("[data-slot=alert]") as HTMLElement;
    expect(within(blanks).getByText("Vendedor › Inscrição estadual")).toBeInTheDocument();
    expect(within(blanks).getByText("Corrija o cadastro e atualize a prévia, ou emita assim e preencha à mão.")).toBeInTheDocument();
    const open = within(blanks).getByRole("link", { name: /Abrir o contrato/ });
    expect(open).toHaveAttribute("target", "_blank");
    expect(open).toHaveTextContent("Abrir o contrato (abre em outra aba)");
    expect(screen.getByText("2 dados em branco no cadastro.")).toBeInTheDocument();
    expect(await screen.findByText("Contrato 004/2026 · João da Silva")).toBeInTheDocument();
  });

  it("validates the free fields on Emitir and sends nothing while they are wrong", async () => {
    const user = userEvent.setup();
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveTemplate(aPublishedTemplate({ published: { number: 1, layout_revision: 1, definition: TWO_FIELDS } }));
    serveContracts();
    servePreview();
    const issued = recorder();
    server.use(
      http.post(url("/printable-forms/issued"), async ({ request }) => {
        issued.bodies.push(await request.json());
        return HttpResponse.json(anIssuedForm(), { status: 201 });
      }),
    );
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    await screen.findByRole("img", { name: /Prévia da página 1/ });
    await user.type(screen.getByRole("textbox", { name: "Quantidade" }), "1.7");
    await user.click(screen.getByRole("button", { name: "Emitir" }));
    expect(await screen.findByText("Preencha Local de entrega.")).toBeInTheDocument();
    expect(screen.getByText("Use vírgula para os decimais.")).toBeInTheDocument();
    expect(issued.bodies).toHaveLength(0);
    await user.clear(screen.getByRole("textbox", { name: "Quantidade" }));
    await user.type(screen.getByRole("textbox", { name: "Quantidade" }), "350,5");
    await user.type(screen.getByRole("textbox", { name: /Local de entrega/ }), "Armazém 3");
    await user.click(screen.getByRole("button", { name: "Emitir" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/formularios/emitidos/${ISSUED_ID}?emitida=1&contrato=${CONTRACT_ID}`));
    const body = issued.bodies[0] as IssueBody;
    expect(body.record_id).toBe(CONTRACT_ID);
    expect(body.free_values).toEqual({ f_localent: "Armazém 3", f_precosac: null, f_qtdsacas: "350.5" });
    expect(body.request_id).toMatch(/^[0-9a-f-]{36}$/);
  });

  it("refuses a number over the cap with the ruling's text", async () => {
    const user = userEvent.setup();
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveTemplate(aPublishedTemplate({ published: { number: 1, layout_revision: 1, definition: TWO_FIELDS } }));
    servePreview();
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    const field = await screen.findByRole("textbox", { name: "Quantidade" });
    await user.type(field, "100000000000,1");
    await user.tab();
    expect(await screen.findByText("Informe um valor entre 0 e 100.000.000.000.")).toBeInTheDocument();
  });

  it("clears the picker when the contract is no longer available at issue", async () => {
    const user = userEvent.setup();
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveTemplate(aPublishedTemplate({ published: { number: 1, layout_revision: 1, definition: aDefinition({ free_fields: [] }) } }));
    serveContracts();
    servePreview();
    server.use(
      http.post(url("/printable-forms/issued"), () =>
        HttpResponse.json(errorJson("record_unavailable", "Este contrato não está mais disponível. Escolha outro."), { status: 422 }),
      ),
    );
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    await screen.findByRole("img", { name: /Prévia da página 1/ });
    await user.click(screen.getByRole("button", { name: "Emitir" }));
    expect(await screen.findByText("Este contrato não está mais disponível. Escolha outro.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o contrato para ver as páginas.")).toBeInTheDocument();
  });

  it("disables Emitir past 10 pages", async () => {
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveTemplate(aPublishedTemplate());
    servePreview(() => issuePreview({ pages: Array.from({ length: 10 }, () => SVG_PAGE), page_count: null, too_long: true }));
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    expect(await screen.findByText("O documento passa de 10 páginas. Encurte os campos livres ou o texto do modelo.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Emitir" })).toHaveAttribute("aria-disabled", "true");
  });

  it("shows the no-permission state before calling when the member cannot see contracts", async () => {
    serveTemplate(aPublishedTemplate());
    const previews = servePreview();
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: member(["printable_form:issue"]) });
    expect(await screen.findByRole("heading", { name: "Você não tem permissão para ver contratos." })).toBeInTheDocument();
    expect(screen.getByText("Para emitir este documento é preciso poder ver contratos. Peça a um dono da companhia.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Emitir" })).not.toBeInTheDocument();
    expect(previews.count).toBe(0);
  });

  it("shows M-25 when a contract document needs partner data the member cannot see", async () => {
    serveTemplate(aPublishedTemplate({ required_permissions: ["contract:read", "partner:read"] }));
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: member(["printable_form:issue", "contract:read"]) });
    expect(await screen.findByRole("heading", { name: "Você não tem permissão para ver parceiros." })).toBeInTheDocument();
    expect(
      screen.getByText("Este documento usa dados do parceiro do contrato. Para emitir, é preciso poder ver parceiros. Peça a um dono da companhia."),
    ).toBeInTheDocument();
  });

  it("shows the archived and the never-published states", async () => {
    serveTemplate(aPublishedTemplate({ archived: true }));
    const { unmount } = renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    expect(await screen.findByText("Este modelo está arquivado. Reative-o para emitir.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para Modelos" })).toBeInTheDocument();
    unmount();
    serveTemplate(aPublishedTemplate({ published: null, published_version: null, status: "draft" }));
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    expect(await screen.findByRole("heading", { name: "Este modelo ainda não foi publicado" })).toBeInTheDocument();
  });

  it("needs nothing typed for a document without record or free fields", async () => {
    serveTemplate(
      aPublishedTemplate({
        required_permissions: [],
        published: { number: 3, layout_revision: 1, definition: aDefinition({ data_source: "none", partner_role: null, free_fields: [], body: [] }) },
      }),
    );
    servePreview();
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: member(["printable_form:issue"]) });
    expect(await screen.findByText("Este documento não precisa de dados. Confira a prévia e emita.")).toBeInTheDocument();
    expect(await screen.findByRole("img", { name: /Prévia da página 1/ })).toBeInTheDocument();
  });

  it("is forbidden without printable_form:issue", () => {
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: member(["printable_form:read"]) });
    expect(screen.queryByRole("button", { name: "Emitir" })).not.toBeInTheDocument();
  });
});
