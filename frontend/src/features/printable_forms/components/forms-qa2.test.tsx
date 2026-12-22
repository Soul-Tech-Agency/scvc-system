import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";

import type { DocumentIssuePreview, IssueBody } from "../api/types";
import { CONTRACT_ID, ISSUED_ID, SVG_PAGE, TEMPLATE_ID, aDefinition, aFreeField, aPublishedTemplate, aSummary, aTemplate, anIssuedForm, anIssuedRow } from "../test/factories";
import { MANAGER, errorJson, member, previewOf, recorder, renderForms, serveBasics, serveBuilderPreview, serveDraftSave, serveTemplate, serveTemplates, url } from "../test/helpers";
import { DocumentIssuePage } from "./issue/document-issue-page";
import { IssuedListPage } from "./issued/issued-list-page";
import { DocumentEditorPage } from "./workbench/document-editor-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

const ISSUER = member(["printable_form:issue", "printable_form:read", "contract:read", "partner:read"]);
const READER = member(["printable_form:read", "printable_form:issue", "contract:read"]);

const ONE_FIELD = aDefinition({ free_fields: [aFreeField({ required: true })] });

function okPreview(): DocumentIssuePreview {
  return { template_version: 1, pages: [SVG_PAGE], page_count: 1, too_long: false, record_label: "Contrato 004/2026 · João da Silva", missing: [], invalid: [] };
}

function serveIssueScreen(definition = ONE_FIELD) {
  setLocation("/formularios/modelos/x/emitir", `contrato=${CONTRACT_ID}`);
  serveBasics();
  serveTemplate(aPublishedTemplate({ published: { number: 1, layout_revision: 1, definition } }));
  server.use(
    http.get(url("/printable-forms/templates/:id/contracts"), () => HttpResponse.json({ data: [], meta: { total: 0, page: 1, per_page: 20 } })),
    http.post(url("/printable-forms/templates/:id/issue-preview"), () => HttpResponse.json({ data: okPreview() })),
  );
}

async function fillAndIssue(user: ReturnType<typeof userEvent.setup>) {
  await screen.findByRole("img", { name: /Prévia da página 1/ });
  await user.type(screen.getByRole("textbox", { name: /Local de entrega/ }), "Armazém 3");
  await user.click(screen.getByRole("button", { name: "Emitir" }));
}

beforeEach(() => resetNavigation());

describe("issuing, API failures", () => {
  it.fails("keeps the values and enables Emitir again on 503 render_busy, then retries with the same request_id", async () => {
    const user = userEvent.setup();
    serveIssueScreen();
    const posts = recorder();
    let calls = 0;
    server.use(
      http.post(url("/printable-forms/issued"), async ({ request }) => {
        posts.bodies.push(await request.json());
        calls += 1;
        if (calls === 1) return HttpResponse.json(errorJson("render_busy", "O sistema está ocupado. Tente de novo em instantes."), { status: 503 });
        return HttpResponse.json({ data: anIssuedForm() }, { status: 201 });
      }),
    );
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    await fillAndIssue(user);
    expect(await screen.findByText("O sistema está ocupado. Tente de novo em instantes.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Local de entrega/ })).toHaveValue("Armazém 3");
    expect(screen.getByRole("button", { name: "Emitir" })).not.toHaveAttribute("aria-disabled", "true");
    expect(router.push).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Emitir" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/formularios/emitidos/${ISSUED_ID}?emitida=1&contrato=${CONTRACT_ID}`));
    const [first, second] = posts.bodies as IssueBody[];
    expect(second.request_id).toBe(first.request_id);
  });

  it("renews the request_id when the values change after a failure", async () => {
    const user = userEvent.setup();
    serveIssueScreen();
    const posts = recorder();
    server.use(
      http.post(url("/printable-forms/issued"), async ({ request }) => {
        posts.bodies.push(await request.json());
        return HttpResponse.json(errorJson("render_busy", "O sistema está ocupado. Tente de novo em instantes."), { status: 503 });
      }),
    );
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    await fillAndIssue(user);
    await screen.findByText("O sistema está ocupado. Tente de novo em instantes.");
    await user.type(screen.getByRole("textbox", { name: /Local de entrega/ }), " 2");
    await user.click(screen.getByRole("button", { name: "Emitir" }));
    await waitFor(() => expect(posts.bodies).toHaveLength(2));
    const [first, second] = posts.bodies as IssueBody[];
    expect(second.request_id).not.toBe(first.request_id);
  });

  it("shows the no-permission state when the issue answers 403", async () => {
    const user = userEvent.setup();
    serveIssueScreen();
    server.use(http.post(url("/printable-forms/issued"), () => HttpResponse.json(errorJson("forbidden", "Você não tem permissão para ver parceiros."), { status: 403 })));
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    await fillAndIssue(user);
    expect(await screen.findByRole("heading", { name: /Você não tem permissão/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Emitir" })).not.toBeInTheDocument();
  });

  it.fails("puts a 422 invalid of a free field on that field", async () => {
    const user = userEvent.setup();
    serveIssueScreen();
    server.use(
      http.post(url("/printable-forms/issued"), () =>
        HttpResponse.json(
          { error: { code: "invalid", message: "Confira os campos.", field: null, details: [{ path: "free_values.f_localent", message: "O texto passa do limite de 60 caracteres." }] } },
          { status: 422 },
        ),
      ),
    );
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    await fillAndIssue(user);
    expect(await screen.findByText("Confira os campos.")).toBeInTheDocument();
    expect(await screen.findByText("O texto passa do limite de 60 caracteres.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Local de entrega/ })).toHaveAttribute("aria-invalid", "true");
  });

  it("warns and refreshes the template on 409 template_version_changed, keeping the typed value", async () => {
    const user = userEvent.setup();
    serveIssueScreen();
    server.use(http.post(url("/printable-forms/issued"), () => HttpResponse.json(errorJson("template_version_changed", "Mudou."), { status: 409 })));
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    await fillAndIssue(user);
    expect(await screen.findByText("O modelo foi atualizado. Confira a prévia e emita de novo.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Local de entrega/ })).toHaveValue("Armazém 3");
  });

  it("keeps the values and warns when the network fails", async () => {
    const user = userEvent.setup();
    serveIssueScreen();
    server.use(http.post(url("/printable-forms/issued"), () => HttpResponse.error()));
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    await fillAndIssue(user);
    await waitFor(() => expect(screen.getByRole("textbox", { name: /Local de entrega/ })).toHaveValue("Armazém 3"));
    expect(await screen.findByRole("button", { name: "Emitir" })).not.toHaveAttribute("aria-disabled", "true");
    expect(router.push).not.toHaveBeenCalled();
  });
});

describe("issue preview, API limits", () => {
  it("shows the busy notice as a status and keeps the last pages on 503 render_busy", async () => {
    serveIssueScreen();
    let calls = 0;
    server.use(
      http.post(url("/printable-forms/templates/:id/issue-preview"), () => {
        calls += 1;
        if (calls === 1) return HttpResponse.json({ data: okPreview() });
        return HttpResponse.json(errorJson("render_busy", "O sistema está ocupado. Tente de novo em instantes."), { status: 503 });
      }),
    );
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    expect(await screen.findByRole("img", { name: /Prévia da página 1/ })).toBeInTheDocument();
    await userEvent.setup().type(screen.getByRole("textbox", { name: /Local de entrega/ }), "Armazém");
    const notice = await screen.findByText("O sistema está ocupado. Tente de novo em instantes.", {}, { timeout: 12000 });
    expect(notice.closest("[role=status]")).not.toBeNull();
    expect(screen.getByRole("img", { name: /Prévia da página 1/ })).toBeInTheDocument();
  });

  it("shows the 413 text as an alert", async () => {
    serveIssueScreen(aDefinition({ free_fields: [] }));
    server.use(http.post(url("/printable-forms/templates/:id/issue-preview"), () => HttpResponse.json(errorJson("payload_too_large", "O pedido é grande demais."), { status: 413 })));
    renderForms(<DocumentIssuePage id={TEMPLATE_ID} />, { membership: ISSUER });
    const notice = await screen.findByText("O pedido é grande demais.");
    expect(notice.closest("[role=alert]")).not.toBeNull();
  });
});

describe("editor preview, API limits", () => {
  async function open() {
    serveBasics();
    serveDraftSave(() => aTemplate());
    serveTemplate(aTemplate());
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    await screen.findByRole("textbox", { name: "Texto do documento" });
  }

  it("shows the 503 notice as a status and offers Atualizar a prévia", async () => {
    serveBuilderPreview(() => HttpResponse.json(errorJson("render_busy", "O sistema está ocupado. Tente de novo em instantes."), { status: 503 }));
    await open();
    const notice = await screen.findByText("O sistema está ocupado. Tente de novo em instantes.", {}, { timeout: 8000 });
    expect(notice.closest("[role=status]")).not.toBeNull();
    expect(screen.getByRole("button", { name: "Atualizar a prévia" })).toBeInTheDocument();
  });

  it("shows the 413 text as an alert", async () => {
    serveBuilderPreview(() => HttpResponse.json(errorJson("payload_too_large", "O pedido é grande demais."), { status: 413 }));
    await open();
    const notice = await screen.findByText("O pedido é grande demais.");
    expect(notice.closest("[role=alert]")).not.toBeNull();
  });

  it("keeps the text and says the network failed when the preview cannot be reached", async () => {
    server.use(http.post(url("/printable-forms/templates/document-preview"), () => HttpResponse.error()));
    await open();
    expect(await screen.findByRole("textbox", { name: "Texto do documento" })).toBeInTheDocument();
    await waitFor(() => expect(document.querySelector("[role=alert]")).not.toBeNull());
  });

  it("draws the preview of the default builder answer", async () => {
    serveBuilderPreview(previewOf());
    await open();
    expect(await screen.findByRole("img", { name: /Prévia da página 1 de 1/ })).toBeInTheDocument();
  });
});

describe("issued list, Modelo filter chip", () => {
  function serveIssued() {
    server.use(http.get(url("/printable-forms/issued"), () => HttpResponse.json({ data: [anIssuedRow()], meta: { total: 1, page: 1, per_page: 20 } })));
  }

  it("shows the chip with the template name from the list and removes the filter", async () => {
    const user = userEvent.setup();
    serveTemplates([aSummary()]);
    serveIssued();
    renderForms(<IssuedListPage />, { membership: READER, searchParams: `modelo=${TEMPLATE_ID}` });
    expect(await screen.findByText("1 formulário")).toBeInTheDocument();
    const chip = await screen.findByRole("button", { name: "Modelo: Contrato de compra de grãos (remover filtro)" });
    await user.click(chip);
    await waitFor(() => expect(screen.queryByRole("button", { name: /Modelo: .*remover filtro/ })).not.toBeInTheDocument());
  });

  it("reads Modelo não encontrado when the template is unknown", async () => {
    serveTemplates([]);
    serveIssued();
    renderForms(<IssuedListPage />, { membership: READER, searchParams: `modelo=${TEMPLATE_ID}` });
    expect(await screen.findByRole("button", { name: "Modelo: Modelo não encontrado (remover filtro)" })).toBeInTheDocument();
  });
});
