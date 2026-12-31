import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { setViewportWidth } from "@/test/match-media";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { failTheReread } from "@/test/reread";

import { TEMPLATE_ID, aSummary, aTemplate } from "../../test/factories";
import { MANAGER, errorJson, member, renderForms, serveTemplates, url } from "../../test/helpers";
import { TemplatesPage } from "./templates-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

const OWNER_ALL = member(["printable_form_template:manage", "printable_form:read", "printable_form:issue"]);

const ROWS = [
  aSummary({ has_draft: true, published_version: 2 }),
  aSummary({ id: "0193a000-0000-7000-8000-000000000011", name: "Ficha de compra", status: "draft", published_version: null, issued_count: 0 }),
  aSummary({ id: "0193a000-0000-7000-8000-000000000012", name: "Contrato antigo", archived: true, issued_count: 8 }),
];

beforeEach(() => resetNavigation());

describe("TemplatesPage", () => {
  it("lists templates with kind, status, version and issued count for a builder", async () => {
    serveTemplates(ROWS);
    renderForms(<TemplatesPage />, { membership: OWNER_ALL });
    expect(await screen.findByRole("heading", { level: 1, name: "Modelos" })).toBeInTheDocument();
    expect(await screen.findByText("3 modelos")).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Lista de modelos de formulário" });
    const first = within(table).getAllByRole("row")[1];
    expect(within(first).getByRole("link", { name: "Contrato de compra de grãos" })).toHaveAttribute("href", `/formularios/modelos/${TEMPLATE_ID}/emitir`);
    expect(within(first).getByText("Documento")).toBeInTheDocument();
    expect(within(first).getByText("Publicado")).toBeInTheDocument();
    expect(within(first).getByText("Rascunho da v3")).toBeInTheDocument();
    expect(within(first).getByRole("link", { name: "Emitir documento Contrato de compra de grãos" })).toBeInTheDocument();
    const draftRow = within(table).getAllByRole("row")[2];
    expect(within(draftRow).getByRole("link", { name: "Ficha de compra" })).toHaveAttribute("href", "/formularios/modelos/0193a000-0000-7000-8000-000000000011/editar");
    expect(within(draftRow).queryByRole("link", { name: /Emitir documento/ })).not.toBeInTheDocument();
    expect(within(table).getByText("Arquivado")).toBeInTheDocument();
  });

  it("sends the filters to the API and keeps them in the URL", async () => {
    const user = userEvent.setup();
    const recorded = serveTemplates(ROWS);
    renderForms(<TemplatesPage />, { membership: OWNER_ALL });
    await screen.findByRole("table");
    await user.click(screen.getByRole("combobox", { name: /Tipo/ }));
    await user.click(await screen.findByRole("option", { name: "Documento" }));
    await waitFor(() => expect(recorded.queries.at(-1)?.get("kind")).toBe("document"));
  });

  it("creates a document template and opens the editor", async () => {
    const user = userEvent.setup();
    serveTemplates([]);
    let body: unknown = null;
    server.use(
      http.post(url("/printable-forms/templates"), async ({ request }) => {
        body = await request.json();
        return HttpResponse.json({ data: aTemplate() }, { status: 201 });
      }),
    );
    renderForms(<TemplatesPage />, { membership: MANAGER });
    expect(await screen.findByRole("heading", { name: "Nenhum modelo ainda" })).toBeInTheDocument();
    await user.click(screen.getAllByRole("button", { name: "Novo modelo" })[0]);
    const dialog = await screen.findByRole("dialog", { name: "Novo modelo" });
    await user.click(within(dialog).getByRole("button", { name: "Criar modelo" }));
    expect(await within(dialog).findByText("Informe o nome do modelo.")).toBeInTheDocument();
    await user.type(within(dialog).getByRole("textbox", { name: "Nome do modelo" }), "Contrato de compra");
    await user.click(within(dialog).getByRole("button", { name: "Criar modelo" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/formularios/modelos/${TEMPLATE_ID}/editar`));
    expect(body).toEqual({ name: "Contrato de compra", kind: "document" });
  });

  it.each(["new", "rename"])("keeps the name typed in the %s dialog when reading the list again answers 403", async (kind) => {
    const user = userEvent.setup();
    serveTemplates(ROWS);
    const { queryClient } = renderForms(<TemplatesPage />, { membership: OWNER_ALL });
    await screen.findByRole("table");
    if (kind === "new") await user.click(screen.getByRole("button", { name: "Novo modelo" }));
    else {
      await user.click(within(screen.getByRole("table")).getByRole("button", { name: "Ações do modelo Ficha de compra" }));
      await user.click(await screen.findByRole("menuitem", { name: "Renomear modelo…" }));
    }
    const field = within(await screen.findByRole("dialog")).getByRole("textbox", { name: kind === "new" ? "Nome do modelo" : "Novo nome" });
    await user.clear(field);
    await user.type(field, "Ficha nova");
    await failTheReread(queryClient, "/printable-forms/templates", 403);
    expect(field).toBeInTheDocument();
    expect(field).toHaveValue("Ficha nova");
    await user.keyboard("{Escape}");
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("removes a template that was never published, with the same word from the menu to the notice", async () => {
    const user = userEvent.setup();
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    const removed: unknown[] = [];
    serveTemplates(ROWS);
    server.use(
      http.delete(url("/printable-forms/templates/:id"), ({ params }) => {
        removed.push(params.id);
        return new HttpResponse(null, { status: 204 });
      }),
    );
    renderForms(<TemplatesPage />, { membership: OWNER_ALL });
    await user.click(await screen.findByRole("button", { name: "Ações do modelo Ficha de compra" }));
    await user.click(await screen.findByRole("menuitem", { name: "Remover modelo…" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o modelo Ficha de compra?" });
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Modelo removido."));
    expect(removed).toEqual([ROWS[1].id]);
  });

  it("puts a name in use on the field", async () => {
    const user = userEvent.setup();
    serveTemplates([]);
    server.use(http.post(url("/printable-forms/templates"), () => HttpResponse.json(errorJson("template_name_in_use", "Já existe um modelo com este nome.", { field: "name" }), { status: 409 })));
    renderForms(<TemplatesPage />, { membership: MANAGER });
    await user.click((await screen.findAllByRole("button", { name: "Novo modelo" }))[0]);
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByRole("textbox", { name: "Nome do modelo" }), "Contrato");
    await user.click(within(dialog).getByRole("button", { name: "Criar modelo" }));
    expect(await within(dialog).findByText("Já existe um modelo com este nome.")).toBeInTheDocument();
  });

  it("opens the two-step dialog when reactivating hits a name in use", async () => {
    const user = userEvent.setup();
    serveTemplates(ROWS);
    server.use(
      http.post(url("/printable-forms/templates/:id/reactivate"), () =>
        HttpResponse.json(errorJson("template_name_in_use", "Já existe um modelo com este nome.", { conflicting_template_id: TEMPLATE_ID }), { status: 409 }),
      ),
    );
    renderForms(<TemplatesPage />, { membership: OWNER_ALL });
    await user.click(await screen.findByRole("button", { name: "Ações do modelo Contrato antigo" }));
    await user.click(await screen.findByRole("menuitem", { name: "Reativar" }));
    const dialog = await screen.findByRole("dialog", { name: "Não foi possível reativar" });
    expect(within(dialog).getByRole("button", { name: "Renomear o modelo ativo" })).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Renomear este modelo (arquivado)" }));
    expect(await screen.findByRole("dialog", { name: "Renomear modelo" })).toBeInTheDocument();
    expect(screen.getByText("Passo 2 de 2")).toBeInTheDocument();
  });

  it("can't be closed nor go back while it renames, so a failure stays in its own window", async () => {
    const user = userEvent.setup();
    let asked = 0;
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    serveTemplates(ROWS);
    server.use(
      http.post(url("/printable-forms/templates/:id/reactivate"), () => {
        asked += 1;
        return asked === 1
          ? HttpResponse.json(errorJson("template_name_in_use", "Já existe um modelo com este nome."), { status: 409 })
          : HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 });
      }),
      http.patch(url("/printable-forms/templates/:id"), async () => {
        await gate;
        return HttpResponse.json({ data: aTemplate() });
      }),
    );
    renderForms(<TemplatesPage />, { membership: OWNER_ALL });
    await user.click(await screen.findByRole("button", { name: "Ações do modelo Contrato antigo" }));
    await user.click(await screen.findByRole("menuitem", { name: "Reativar" }));
    await user.click(await screen.findByRole("button", { name: "Renomear este modelo (arquivado)" }));
    await user.type(await screen.findByRole("textbox", { name: "Novo nome" }), "Contrato de 2025");
    await user.click(screen.getByRole("button", { name: "Renomear e reativar" }));

    const dialog = screen.getByRole("dialog", { name: "Renomear modelo" });
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Voltar" })).toBeDisabled());
    await user.keyboard("{Escape}");
    expect(dialog).toBeInTheDocument();

    release();
    await waitFor(() => expect(dialog).toHaveAccessibleName("Renomeado, falta reativar"));
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeEnabled();
  });

  it("can't be closed while it reactivates the renamed template", async () => {
    const user = userEvent.setup();
    let asked = 0;
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    serveTemplates(ROWS);
    server.use(
      http.post(url("/printable-forms/templates/:id/reactivate"), async () => {
        asked += 1;
        if (asked === 1) return HttpResponse.json(errorJson("template_name_in_use", "Já existe um modelo com este nome."), { status: 409 });
        if (asked === 2) return HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 });
        await gate;
        return HttpResponse.json({ data: aTemplate() });
      }),
      http.patch(url("/printable-forms/templates/:id"), () => HttpResponse.json({ data: aTemplate() })),
    );
    renderForms(<TemplatesPage />, { membership: OWNER_ALL });
    await user.click(await screen.findByRole("button", { name: "Ações do modelo Contrato antigo" }));
    await user.click(await screen.findByRole("menuitem", { name: "Reativar" }));
    await user.click(await screen.findByRole("button", { name: "Renomear este modelo (arquivado)" }));
    await user.type(await screen.findByRole("textbox", { name: "Novo nome" }), "Contrato de 2025");
    await user.click(screen.getByRole("button", { name: "Renomear e reativar" }));

    const dialog = await screen.findByRole("dialog", { name: "Renomeado, falta reativar" });
    await user.click(within(dialog).getByRole("button", { name: "Reativar" }));
    await waitFor(() => expect(asked).toBe(3));
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    await user.keyboard("{Escape}");
    expect(dialog).toBeInTheDocument();

    release();
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
  });

  it("shows only usable templates and no status filter to who only issues", async () => {
    const recorded = serveTemplates([aSummary()]);
    renderForms(<TemplatesPage />, { membership: member(["printable_form:issue", "printable_form:read"]) });
    expect(await screen.findByRole("link", { name: "Emitir documento Contrato de compra de grãos" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /Situação/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Novo modelo" })).not.toBeInTheDocument();
    expect(recorded.queries[0].get("status")).toBeNull();
  });

  it("hides the company-wide issued count from who only issues", async () => {
    serveTemplates([aSummary({ issued_count: 41 })]);
    renderForms(<TemplatesPage />, { membership: member(["printable_form:issue"]) });
    const table = await screen.findByRole("table", { name: "Lista de modelos de formulário" });
    expect(within(table).queryByRole("columnheader", { name: "Emitidas" })).not.toBeInTheDocument();
    expect(within(table).queryByText("41")).not.toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole("button", { name: "Ações do modelo Contrato de compra de grãos" }));
    expect(screen.queryByRole("menuitem", { name: "Ver formulários emitidos" })).not.toBeInTheDocument();
  });

  it("shows the issued count without the link to who manages but does not read", async () => {
    serveTemplates([aSummary({ issued_count: 41 })]);
    renderForms(<TemplatesPage />, { membership: member(["printable_form_template:manage"]) });
    const table = await screen.findByRole("table", { name: "Lista de modelos de formulário" });
    expect(within(table).getByText("41")).toBeInTheDocument();
    expect(within(table).queryByRole("link", { name: "41" })).not.toBeInTheDocument();
  });

  it("leaves the issued count out of the phone row of who only issues", async () => {
    setViewportWidth(360);
    serveTemplates([aSummary({ issued_count: null })]);
    renderForms(<TemplatesPage />, { membership: member(["printable_form:issue"]) });
    expect(await screen.findByText("Contrato de compra de grãos")).toBeInTheDocument();
    expect(screen.queryByText(/emitidas?$/)).not.toBeInTheDocument();
  });

  it("links the issued count to the filtered list for who reads", async () => {
    serveTemplates([aSummary({ issued_count: 41 })]);
    renderForms(<TemplatesPage />, { membership: member(["printable_form:read"]) });
    expect(await screen.findByRole("link", { name: "41" })).toHaveAttribute("href", `/formularios/emitidos?modelo=${TEMPLATE_ID}`);
  });

  it("shows the empty state for who only issues and forbids without permission", async () => {
    serveTemplates([]);
    const { unmount } = renderForms(<TemplatesPage />, { membership: member(["printable_form:issue"]) });
    expect(await screen.findByRole("heading", { name: "Nenhum modelo para emitir" })).toBeInTheDocument();
    unmount();
    renderForms(<TemplatesPage />, { membership: member(["partner:read"]) });
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });
});
