import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ALREADY_SAVED_MESSAGE, LOST_ANSWER_MESSAGE } from "@/lib/api/register-key";
import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";
import { setViewportWidth } from "@/test/match-media";
import { failTheReread } from "@/test/reread";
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
      return value instanceof Response ? value : HttpResponse.json({ data: value });
    }),
  );
  return recorded;
}

function serveContracts() {
  server.use(
    http.get(url("/printable-forms/templates/:id/contracts"), () =>
      HttpResponse.json({ data: [
          {
            id: CONTRACT_ID,
            number: "004/2026",
            partner_name: "João da Silva",
            product_name: "Soja",
            harvest_name: "2026/27",
            quantity_grams: 60000000,
            quantity_text: "1.000,00 sc",
            closed: false,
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
            closed: true,
            created_at: "2026-11-05T10:00:00-03:00",
          },
        ], meta: { total: 2, page: 1, per_page: 20 } }),
    ),
  );
}

const BY_VALUE = "Este contrato é por valor. A quantidade de sacas vai sair como «—».";

function serveContract(quantityOf: (id: string) => number | null) {
  const recorded = recorder();
  server.use(
    http.get(url("/contracts/:id"), ({ params }) => {
      recorded.count += 1;
      return HttpResponse.json({ data: { id: params.id, quantity: quantityOf(String(params.id)) } });
    }),
  );
  return recorded;
}

const TWO_FIELDS = aDefinition({
  free_fields: [aFreeField({ required: true }), { id: "f_precosac", label: "Preço", type: "money", required: false }, { id: "f_qtdsacas", label: "Quantidade", type: "number", decimals: 1, required: false }],
});

beforeEach(() => {
  window.sessionStorage.clear();
  resetNavigation();
  serveBasics();
  serveContracts();
});

describe("DocumentIssuePage", () => {
  it("keeps what was typed when reading the template again fails", async () => {
    serveTemplate(aPublishedTemplate({ published: { number: 1, layout_revision: 1, definition: TWO_FIELDS } }));
    servePreview();
    const { queryClient } = renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    const field = await screen.findByRole("textbox", { name: /Local de entrega/ });
    await userEvent.type(field, "Armazém 2");
    await failTheReread(queryClient, "/printable-forms/templates/:id");
    expect(field).toBeInTheDocument();
    expect(field).toHaveValue("Armazém 2");
  });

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

  it("warns above Emitir that the quantity of a contract by value prints as a dash, and blocks nothing", async () => {
    const user = userEvent.setup();
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveTemplate(aPublishedTemplate({ uses_quantity: true }));
    servePreview();
    const contracts = serveContract((id) => (id === CONTRACT_ID ? null : 30_000_000));
    const { queryClient } = renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    expect(await screen.findByText(BY_VALUE)).toBeInTheDocument();
    const issue = screen.getByRole("button", { name: "Emitir" });
    expect(issue).toHaveAccessibleDescription(BY_VALUE);
    expect(issue).toBeEnabled();
    expect(issue).not.toHaveAttribute("aria-disabled");

    await user.click(screen.getByRole("combobox", { name: /Escolha o contrato/ }));
    await user.click(await screen.findByRole("option", { name: /Ana Lima/ }));
    await waitFor(() => expect(contracts.count).toBe(2));
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(screen.queryByText(BY_VALUE)).not.toBeInTheDocument();
  });

  it.each([
    ["the contract has a quantity", true, 60_000_000, 1],
    ["the template prints no quantity", false, null, 0],
  ])("says nothing about the quantity when %s", async (_why, usesQuantity, quantity, reads) => {
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveTemplate(aPublishedTemplate({ uses_quantity: usesQuantity }));
    servePreview();
    const contracts = serveContract(() => quantity);
    const { queryClient } = renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    await screen.findByRole("img", { name: /Prévia da página 1/ });
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(contracts.count).toBe(reads);
    expect(screen.queryByText(BY_VALUE)).not.toBeInTheDocument();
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
        return HttpResponse.json({ data: anIssuedForm() }, { status: 201 });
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

describe("DocumentIssuePage, when the server asks to wait", () => {
  it.each([
    [429, "too_many_requests", "Cada pessoa emite no máximo 60 documentos em 10 minutos. Espere alguns minutos e tente de novo."],
    [503, "render_busy", "O sistema está ocupado. Tente de novo em instantes."],
  ])("says so with the focus on it, also from the phone's Prévia, and keeps what was typed (%i %s)", async (status, code, message) => {
    setViewportWidth(360);
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveTemplate(aPublishedTemplate({ published: { number: 1, layout_revision: 1, definition: TWO_FIELDS } }));
    servePreview();
    server.use(http.post(url("/printable-forms/issued"), () => HttpResponse.json(errorJson(code, message), { status })));
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    await userEvent.type(await screen.findByRole("textbox", { name: /Local de entrega/ }), "Armazém 3");
    await userEvent.click(screen.getByRole("tab", { name: "Prévia" }));
    await userEvent.click(screen.getByRole("button", { name: "Emitir" }));

    const alert = (await screen.findByText(message)).closest('[role="alert"]');
    await waitFor(() => expect(alert).toHaveFocus());
    expect(alert?.closest('[role="tabpanel"]')).toBeNull();
    expect(screen.queryByText(/^Corrija \d/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Emitir" })).toBeEnabled();
    expect(router.push).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole("tab", { name: "Dados" }));
    expect(screen.getByRole("textbox", { name: /Local de entrega/ })).toHaveValue("Armazém 3");
  });
});

describe("DocumentIssuePage, refused from the phone's Prévia", () => {
  const dataTab = () => screen.getByRole("tab", { name: "Dados" });
  const place = () => screen.findByRole("textbox", { name: /Local de entrega/ });

  async function issueFromThePreview(location: string) {
    setViewportWidth(360);
    setLocation("/formularios/modelos/x/emitir", location);
    serveTemplate(aPublishedTemplate({ published: { number: 1, layout_revision: 1, definition: TWO_FIELDS } }));
    servePreview();
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    return async (typed: string | null) => {
      if (typed) await userEvent.type(await place(), typed);
      await userEvent.click(await screen.findByRole("tab", { name: "Prévia" }));
      expect(dataTab()).toHaveAttribute("aria-selected", "false");
      await userEvent.click(screen.getByRole("button", { name: "Emitir" }));
    };
  }

  it.each([
    ["the contract is gone", 422, errorJson("record_unavailable", "Este contrato não está mais disponível. Escolha outro."), "Este contrato não está mais disponível. Escolha outro."],
    ["the template was updated", 409, errorJson("template_version_changed", "Mudou."), "O modelo foi atualizado. Confira a prévia e emita de novo."],
    ["the document is too long", 422, errorJson("document_too_long", "O documento passa de 10 páginas."), "O documento passa de 10 páginas."],
    [
      "a field is refused",
      422,
      errorJson("invalid", "Corrija os campos marcados.", { details: [{ path: "free_values.f_localent", message: "Use só letras e números." }] }),
      "Corrija os campos marcados.",
    ],
  ])("opens Dados with the focus on the notice when %s", async (_why, status, body, message) => {
    server.use(http.post(url("/printable-forms/issued"), () => HttpResponse.json(body, { status })));
    const issue = await issueFromThePreview(`contrato=${CONTRACT_ID}`);
    await issue("Armazém 3");

    const notice = (await screen.findByText(message)).closest('[role="alert"]');
    await waitFor(() => expect(notice).toHaveFocus());
    expect(dataTab()).toHaveAttribute("aria-selected", "true");
    expect(notice?.closest('[role="tabpanel"]')).toHaveAttribute("data-state", "active");
    expect(await place()).toHaveValue("Armazém 3");
  });

  it("opens Dados on the field left empty, without sending", async () => {
    const issue = await issueFromThePreview(`contrato=${CONTRACT_ID}`);
    await issue(null);

    expect(await screen.findByText("Preencha Local de entrega.")).toBeInTheDocument();
    expect(dataTab()).toHaveAttribute("aria-selected", "true");
    const field = await place();
    await waitFor(() => expect(field).toHaveFocus());
  });

  it("opens Dados when no contract was chosen, without sending", async () => {
    const issue = await issueFromThePreview("");
    await issue("Armazém 3");

    expect(await screen.findByText("Escolha o contrato.")).toBeInTheDocument();
    expect(dataTab()).toHaveAttribute("aria-selected", "true");
    await waitFor(() => expect(document.activeElement).toHaveAccessibleDescription("Escolha o contrato."));
  });
});

describe("DocumentIssuePage, sending again", () => {
  const REUSED = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";
  const BUSY = "O sistema está ocupado. Tente de novo em instantes.";
  const DOCUMENT = `/formularios/emitidos/${ISSUED_ID}`;

  function serveIssue() {
    const world = { answers: true, busy: false, sent: [] as IssueBody[], saved: new Map<string, string>() };
    setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
    serveTemplate(aPublishedTemplate({ published: { number: 1, layout_revision: 1, definition: TWO_FIELDS } }));
    servePreview();
    server.use(
      http.post(url("/printable-forms/issued"), async ({ request }) => {
        const sent = (await request.json()) as IssueBody;
        world.sent.push(sent);
        const text = JSON.stringify(sent);
        if (world.busy) return HttpResponse.json(errorJson("render_busy", BUSY), { status: 503 });
        const earlier = world.saved.get(sent.request_id);
        if (earlier !== undefined && earlier !== text) return HttpResponse.json(errorJson("idempotency_key_reused", REUSED), { status: 422 });
        world.saved.set(sent.request_id, text);
        if (!world.answers) return HttpResponse.error();
        return HttpResponse.json({ data: anIssuedForm() }, { status: earlier === undefined ? 201 : 200 });
      }),
    );
    return world;
  }

  const open = () => renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
  const issue = () => userEvent.click(screen.getByRole("button", { name: "Emitir" }));
  const alertSays = (text: string) =>
    waitFor(() => {
      const alert = document.querySelector("[data-form-alert]");
      expect(alert).toHaveTextContent(text);
      expect(alert).toHaveFocus();
    });

  async function fill(text = "Armazém 3") {
    await screen.findByRole("img", { name: /Prévia da página 1/ });
    const field = screen.getByRole("textbox", { name: /Local de entrega/ });
    await userEvent.clear(field);
    await userEvent.type(field, text);
  }

  async function lose(world: ReturnType<typeof serveIssue>) {
    world.answers = false;
    await issue();
    await alertSays(LOST_ANSWER_MESSAGE);
    world.answers = true;
  }

  it("says it was already saved when the same form is sent again", async () => {
    const info = vi.spyOn(notify, "info");
    const world = serveIssue();
    open();
    await fill();
    await lose(world);
    await issue();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`${DOCUMENT}?contrato=${CONTRACT_ID}`));
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED_MESSAGE);
    expect(world.sent[1]).toEqual(world.sent[0]);
    expect(world.saved.size).toBe(1);
  });

  it("says it was already saved when the answer was lost after a busy one", async () => {
    const info = vi.spyOn(notify, "info");
    const world = serveIssue();
    open();
    await fill();
    world.busy = true;
    await issue();
    expect(await screen.findByText(BUSY)).toBeInTheDocument();
    world.busy = false;
    await lose(world);
    await issue();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`${DOCUMENT}?contrato=${CONTRACT_ID}`));
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED_MESSAGE);
    expect(world.saved.size).toBe(1);
  });

  it("keeps the pending request_id when the next try is busy", async () => {
    const world = serveIssue();
    open();
    await fill();
    await lose(world);
    world.busy = true;
    await issue();
    expect(await screen.findByText(BUSY)).toBeInTheDocument();
    world.busy = false;
    await issue();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`${DOCUMENT}?contrato=${CONTRACT_ID}`));
    expect(new Set(world.sent.map((sent) => sent.request_id)).size).toBe(1);
    expect(world.saved.size).toBe(1);
  });

  it("asks in a page opened again, and issues another only when asked", async () => {
    const world = serveIssue();
    const first = open();
    await fill();
    await lose(world);
    first.unmount();

    open();
    await fill();
    await issue();
    await alertSays(ALREADY_SAVED_MESSAGE);
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("link", { name: "Ver formulários emitidos (abre em outra aba)" })).toHaveAttribute("href", "/formularios/emitidos");
    expect(world.saved.size).toBe(1);

    await userEvent.click(screen.getByRole("button", { name: "Registrar outro" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`${DOCUMENT}?emitida=1&contrato=${CONTRACT_ID}`));
    expect(world.saved.size).toBe(2);
  });

  it("asks when the earlier document was issued with other data", async () => {
    const world = serveIssue();
    open();
    await fill();
    await lose(world);
    await fill("Armazém 4");
    await issue();
    await alertSays(REUSED);
    expect(world.sent[1].request_id).toBe(world.sent[0].request_id);
    expect(screen.getByRole("button", { name: "Registrar outro" })).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });
});
