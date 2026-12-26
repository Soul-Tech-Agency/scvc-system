import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { failTheReread } from "@/test/reread";

import type { DocumentDefinition } from "../../api/types";
import { TEMPLATE_ID, aDefinition, aPublishedTemplate, aTemplate } from "../../test/factories";
import {
  MANAGER,
  errorJson,
  member,
  previewOf,
  renderForms,
  serveBasics,
  serveBuilderPreview,
  serveDraftSave,
  serveTemplate,
  serveTemplateError,
  url,
} from "../../test/helpers";
import { DocumentEditorPage } from "./document-editor-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

beforeEach(() => {
  resetNavigation();
  serveBasics();
  serveDraftSave(() => aTemplate());
});

async function openEditor(template = aTemplate()) {
  serveTemplate(template);
  const preview = serveBuilderPreview();
  const { queryClient } = renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
  const editor = await screen.findByRole("textbox", { name: "Texto do documento" });
  return { editor, preview, queryClient };
}

describe("DocumentEditorPage", () => {
  it("shows the text with its chips named by the catalog, the counters and the panes", async () => {
    const { editor } = await openEditor();
    expect(screen.getByRole("heading", { level: 1, name: "Contrato de compra de grãos" })).toBeInTheDocument();
    expect(within(editor).getByRole("img", { name: "Variável: Contrato, Número" })).toBeInTheDocument();
    expect(within(editor).getByRole("img", { name: "Variável: Vendedor, Nome" })).toBeInTheDocument();
    expect(within(editor).getByRole("img", { name: "Variável: Campos livres, Local de entrega" })).toBeInTheDocument();
    expect(editor).toHaveAttribute("aria-multiline", "true");
    expect(screen.getByText(/de 50\.000 caracteres · 3 de 300 variáveis/)).toBeInTheDocument();
    expect(screen.getByRole("toolbar", { name: "Formatação do texto" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Dados e campos do modelo" })).toBeInTheDocument();
    expect(await screen.findByRole("img", { name: /Prévia da página 1 de 1 do modelo Contrato de compra de grãos/ })).toBeInTheDocument();
  });

  it("marks the chips a new data source does not offer, at once, and counts them", async () => {
    const user = userEvent.setup();
    const { editor } = await openEditor();
    await user.click(screen.getByRole("combobox", { name: "Dados do documento" }));
    await user.click(await screen.findByRole("option", { name: "Nenhum registro" }));
    expect(await within(editor).findByRole("img", { name: "Variável: Parceiro, Nome. Esta variável não existe para os dados escolhidos." })).toBeInTheDocument();
    const alert = screen.getAllByText("2 variáveis não existem para os dados escolhidos.").find((node) => node.closest("[data-slot=alert]"));
    expect(alert).toBeDefined();
    expect(screen.getByText("O documento não usa um cadastro. Use campos livres para o que muda.")).toBeInTheDocument();
  });

  it("renames the partner chips when the role changes", async () => {
    const user = userEvent.setup();
    const { editor } = await openEditor(aTemplate({ draft: { number: 1, row_version: 1, updated_at: "", definition: aDefinition({ data_source: "partner", partner_role: "partner" }) } }));
    expect(within(editor).getByRole("img", { name: "Variável: Parceiro, Nome" })).toBeInTheDocument();
    await user.click(screen.getByRole("combobox", { name: "Como o parceiro é chamado no documento" }));
    await user.click(await screen.findByRole("option", { name: "Produtor" }));
    expect(await within(editor).findByRole("img", { name: "Variável: Produtor, Nome" })).toBeInTheDocument();
  });

  it("does not offer Contrato de compra on a farm", async () => {
    const user = userEvent.setup();
    serveTemplate(aTemplate({ draft: { number: 1, row_version: 1, updated_at: "", definition: aDefinition({ data_source: "none", partner_role: null }) } }));
    serveBuilderPreview();
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER, kind: "farm" });
    await user.click(await screen.findByRole("combobox", { name: "Dados do documento" }));
    expect(screen.queryByRole("option", { name: "Contrato de compra" })).not.toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Contrato de venda" })).toBeInTheDocument();
  });

  it("inserts a variable from the picker, searched by group and item, and saves the draft", async () => {
    const user = userEvent.setup();
    const saves = serveDraftSave(() => aTemplate({ draft: { number: 1, row_version: 2, updated_at: "", definition: aDefinition() } }));
    const { editor } = await openEditor();
    await user.click(screen.getByRole("button", { name: "Inserir variável" }));
    await user.type(await screen.findByRole("combobox", { name: "Buscar variável" }), "vendedor cpf");
    expect(screen.queryByRole("option", { name: /Razão social/ })).not.toBeInTheDocument();
    await user.click(screen.getByRole("option", { name: /CPF\/CNPJ/ }));
    expect(await within(editor).findByRole("img", { name: "Variável: Vendedor, CPF/CNPJ" })).toBeInTheDocument();
    expect(screen.getByText(/4 de 300 variáveis/)).toBeInTheDocument();
    await waitFor(() => expect(saves.count).toBe(1), { timeout: 8000 });
    const body = saves.bodies[0] as { definition: DocumentDefinition; row_version: number };
    expect(body.row_version).toBe(1);
    expect(JSON.stringify(body.definition.body)).toContain('"key":"partner.document"');
    expect(await screen.findByText(/Salvo às/)).toBeInTheDocument();
  });

  it("says Não salvo and offers a retry when the save fails", async () => {
    const user = userEvent.setup();
    serveDraftSave(() => HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 }));
    await openEditor();
    await user.click(screen.getByRole("button", { name: "Inserir variável" }));
    await user.click(await screen.findByRole("option", { name: /Hoje por extenso/ }));
    expect(await screen.findByText("Não salvo", {}, { timeout: 8000 })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("opens the conflict dialog on 409 and reloads", async () => {
    const user = userEvent.setup();
    serveDraftSave(() => HttpResponse.json(errorJson("conflict", "Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual."), { status: 409 }));
    await openEditor();
    await user.click(screen.getByRole("button", { name: "Inserir variável" }));
    await user.click(await screen.findByRole("option", { name: /Hoje por extenso/ }));
    const dialog = await screen.findByRole("alertdialog", { name: "Este rascunho mudou" }, { timeout: 8000 });
    await user.click(within(dialog).getByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("keeps the editor and says the error when Recarregar fails", async () => {
    const user = userEvent.setup();
    serveDraftSave(() => HttpResponse.json(errorJson("conflict", "Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual."), { status: 409 }));
    const { editor } = await openEditor();
    await user.click(screen.getByRole("button", { name: "Inserir variável" }));
    await user.click(await screen.findByRole("option", { name: /Hoje por extenso/ }));
    const dialog = await screen.findByRole("alertdialog", { name: "Este rascunho mudou" }, { timeout: 8000 });
    const said = vi.spyOn(notify, "error");
    serveTemplateError(500, "internal", "Erro interno. Tente novamente.");
    await user.click(within(dialog).getByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(said).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(editor).toBeInTheDocument();
    expect(screen.getByText(/4 de 300 variáveis/)).toBeInTheDocument();
  });

  it("highlights the unprintable character a preview refuses and selects it", async () => {
    const user = userEvent.setup();
    serveTemplate(aTemplate());
    serveBuilderPreview(() =>
      HttpResponse.json(
        errorJson("invalid", "O texto tem caracteres que não podem ser impressos.", {
          details: [{ path: "body.0.content.0", message: "O texto tem caracteres que não podem ser impressos.", offset: 3 }],
        }),
        { status: 422 },
      ),
    );
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    const alert = await screen.findByText("O texto tem caracteres que não podem ser impressos.");
    expect(document.querySelector("[data-unprintable]")?.textContent).toBe("T");
    expect(screen.getByText("Corrija os campos marcados para atualizar a prévia.")).toBeInTheDocument();
    await user.click(within(alert.closest("[data-slot=alert]") as HTMLElement).getByRole("button", { name: "Ir ao caractere" }));
  });

  it("disables Publicar past 10 pages and draws the 11th page placeholder", async () => {
    serveTemplate(aTemplate());
    serveBuilderPreview(previewOf({ pages: Array.from({ length: 10 }, () => "<svg xmlns='http://www.w3.org/2000/svg'/>"), page_count: 12, too_long: true }));
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    expect(await screen.findByText("O documento passa de 10 páginas. Encurte o texto ou divida em dois modelos.")).toBeInTheDocument();
    expect(screen.getByText("O documento passa de 10 páginas.")).toBeInTheDocument();
    expect(screen.getAllByRole("img", { name: /Prévia da página/ })).toHaveLength(10);
    expect(screen.getByText("Página 10 de 12")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Publicar" })).toHaveAttribute("aria-disabled", "true");
  });

  it("publishes after the confirmation and goes back to Modelos", async () => {
    const user = userEvent.setup();
    let published = false;
    server.use(
      http.post(url("/printable-forms/templates/:id/publish"), () => {
        published = true;
        return HttpResponse.json({ data: aPublishedTemplate() });
      }),
    );
    await openEditor();
    await user.click(screen.getByRole("button", { name: "Publicar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Publicar a versão 1 de Contrato de compra de grãos?" });
    expect(within(dialog).getByText("Depois de publicada, a versão não muda. Para alterar, você cria uma nova versão.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Publicar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/formularios/modelos?publicado=${TEMPLATE_ID}`));
    expect(published).toBe(true);
  });

  it("lists every publish problem at once, each a link to its place", async () => {
    const user = userEvent.setup();
    server.use(
      http.post(url("/printable-forms/templates/:id/publish"), () =>
        HttpResponse.json(
          errorJson("invalid", "O modelo tem itens incompletos.", {
            details: [
              { path: "body.0.content.1", message: "Esta variável não existe para os dados escolhidos." },
              { path: "signatures.lines.0.label", message: "Escreva o rótulo da assinatura." },
              { path: "body", message: "O documento passa de 10 páginas. Encurte o texto ou divida em dois modelos." },
            ],
          }),
          { status: 422 },
        ),
      ),
    );
    await openEditor();
    await user.click(screen.getByRole("button", { name: "Publicar" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Publicar" }));
    const heading = await screen.findByRole("heading", { name: "O modelo tem itens incompletos." });
    await waitFor(() => expect(heading).toHaveFocus());
    expect(screen.getByText("3 problemas")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Texto, variável Contrato › Número: Esta variável não existe para os dados escolhidos." })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Assinaturas, linha 1: Escreva o rótulo da assinatura." })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Documento: O documento passa de 10 páginas. Encurte o texto ou divida em dois modelos." })).toBeInTheDocument();
  });

  it("creates a free field and refuses to remove one that is in the text", async () => {
    const user = userEvent.setup();
    await openEditor();
    await user.click(screen.getByRole("button", { name: "Ações do campo livre Local de entrega" }));
    const remove = await screen.findByRole("menuitem", { name: /Remover/ });
    expect(remove).toHaveAttribute("aria-disabled", "true");
    expect(within(remove).getByText("Este campo está no texto. Remova-o do texto antes.")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: "Novo campo livre" }));
    const dialog = await screen.findByRole("dialog", { name: "Novo campo livre" });
    await user.click(within(dialog).getByRole("button", { name: "Criar campo" }));
    expect(await within(dialog).findByText("Escreva o rótulo do campo livre.")).toBeInTheDocument();
    await user.type(within(dialog).getByRole("textbox", { name: "Rótulo" }), "local de ENTREGA");
    await user.click(within(dialog).getByRole("button", { name: "Criar campo" }));
    expect(await within(dialog).findByText("Já existe um campo livre com este rótulo.")).toBeInTheDocument();
    await user.clear(within(dialog).getByRole("textbox", { name: "Rótulo" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Rótulo" }), "Prazo de retirada");
    await user.click(within(dialog).getByRole("button", { name: "Criar campo" }));
    const list = await screen.findByRole("list", { name: "Campos livres do modelo" });
    expect(within(list).getByText("Prazo de retirada")).toBeInTheDocument();
    expect(within(list).getByText("Texto curto · fora do texto")).toBeInTheDocument();
  });

  it("adds a signature block and validates the label on blur", async () => {
    const user = userEvent.setup();
    await openEditor();
    await user.click(screen.getByRole("button", { name: "Adicionar assinaturas" }));
    const label = await screen.findByRole("textbox", { name: "Rótulo" });
    await waitFor(() => expect(label).toHaveFocus());
    await user.tab();
    await user.tab();
    expect(await screen.findByText("Escreva o rótulo da assinatura.")).toBeInTheDocument();
  });

  it("cleans a paste from Word and says what was dropped", async () => {
    const { editor } = await openEditor();
    const data = {
      types: ["text/html", "text/plain"],
      getData: (type: string) => (type === "text/html" ? '<p><span style="font-family: Arial">Cláusula</span><img src="x"></p>' : "Cláusula"),
    };
    fireEvent.paste(editor, { clipboardData: data });
    expect(await screen.findByText("Colado só com a formatação que o documento usa. Fontes, cores, imagens e tabelas ficaram de fora.")).toBeInTheDocument();
  });

  it("shows the published state with Criar nova versão when there is no draft", async () => {
    const user = userEvent.setup();
    serveTemplate(aPublishedTemplate());
    let started = false;
    server.use(
      http.post(url("/printable-forms/templates/:id/draft"), () => {
        started = true;
        return HttpResponse.json({ data: aTemplate({ published_version: 1, draft: { number: 2, row_version: 1, updated_at: "", definition: aDefinition() } }) }, { status: 201 });
      }),
    );
    serveBuilderPreview();
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    expect(await screen.findByRole("heading", { name: "Este modelo está publicado" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Criar nova versão" }));
    expect(await screen.findByRole("textbox", { name: "Texto do documento" })).toBeInTheDocument();
    expect(started).toBe(true);
    expect(screen.getByText("Rascunho da v2")).toBeInTheDocument();
  });

  it("is read-only for an archived template", async () => {
    serveTemplate(aPublishedTemplate({ archived: true }));
    serveBuilderPreview();
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    expect(await screen.findByText("Este modelo está arquivado. Reative-o para editar.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Texto do documento" })).toHaveAttribute("contenteditable", "false");
    expect(screen.getByRole("button", { name: "Publicar" })).toBeDisabled();
  });

  it("shows not found and forbidden states", async () => {
    serveTemplateError(404, "not_found", "Registro não encontrado.");
    const { unmount } = renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    expect(await screen.findByRole("link", { name: "Voltar para Modelos" })).toBeInTheDocument();
    unmount();
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: member(["printable_form:read"]) });
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toBeInTheDocument();
  });

  it.each(["/printable-forms/templates/:id", "/printable-forms/limits", "/printable-forms/document-catalog"])(
    "keeps what was written when reading %s again fails",
    async (path) => {
      const user = userEvent.setup();
      const { editor, queryClient } = await openEditor();
      await user.click(screen.getByRole("button", { name: "Inserir variável" }));
      await user.click(await screen.findByRole("option", { name: /Hoje por extenso/ }));
      expect(screen.getByText(/4 de 300 variáveis/)).toBeInTheDocument();
      await failTheReread(queryClient, path);
      expect(editor).toBeInTheDocument();
      expect(screen.getByText(/4 de 300 variáveis/)).toBeInTheDocument();
    },
  );
});
