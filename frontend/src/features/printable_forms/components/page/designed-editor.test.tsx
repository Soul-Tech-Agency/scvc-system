import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import type { DocumentDefinition } from "../../api/types";
import { PRESETS } from "../../lib/design";
import { LIMITS, TEMPLATE_ID, aDefinition, aTemplate } from "../../test/factories";
import {
  MANAGER,
  errorJson,
  previewOf,
  recorder,
  renderForms,
  serveBasics,
  serveBuilderPreview,
  serveDraftSave,
  serveTemplate,
  serveTemplateError,
  url,
} from "../../test/helpers";
import { DocumentEditorPage } from "../workbench/document-editor-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

const designed = (overrides: Partial<DocumentDefinition> = {}) => aDefinition({ format: 2, style: PRESETS.classico, ...overrides });
const draftOf = (definition: DocumentDefinition, rowVersion = 1) => aTemplate({ draft: { number: 1, row_version: rowVersion, updated_at: "", definition } });

beforeEach(() => {
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
  resetNavigation();
  serveBasics();
  server.use(http.get(url("/printable-forms/limits"), () => HttpResponse.json({ data: { ...LIMITS, designed_format: true } })));
});

async function openEditor(definition: DocumentDefinition, preview = previewOf()) {
  serveTemplate(draftOf(definition));
  const saves = serveDraftSave(() => draftOf(definition, 2));
  const previews = serveBuilderPreview(preview);
  renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
  const editor = await screen.findByRole("textbox", { name: "Texto do documento" });
  return { editor, saves, previews };
}

const lastDefinition = (saves: { bodies: unknown[] }) => (saves.bodies.at(-1) as { definition: DocumentDefinition }).definition;

function serveConversion() {
  const calls = recorder();
  server.use(
    http.post(url("/printable-forms/templates/convert-definition"), async ({ request }) => {
      const body = (await request.json()) as { definition: DocumentDefinition };
      calls.bodies.push(body);
      calls.count += 1;
      return HttpResponse.json({ data: { definition: { ...body.definition, format: 2, style: PRESETS.classico } } });
    }),
  );
  return calls;
}

describe("the designed editor", () => {
  it("fills the values of a ready-made style, saves them and goes back with Desfazer", async () => {
    const user = userEvent.setup();
    const { saves } = await openEditor(designed());
    await user.click(screen.getByRole("radio", { name: "Campo: Verde, DejaVu Sans" }));
    expect(screen.getByRole("radio", { name: "Em caixa" })).toBeChecked();
    expect(document.querySelector('[data-heading="1"]')).toHaveAttribute("data-box", "start");
    await waitFor(() => expect(saves.count).toBeGreaterThan(0), { timeout: 8000 });
    expect(lastDefinition(saves)).toMatchObject({ format: 2, style: PRESETS.campo, body: aDefinition().body });
    await user.click(screen.getByRole("button", { name: "Desfazer" }));
    expect(screen.getByRole("radio", { name: "Clássico: Preto, DejaVu Sans" })).toBeChecked();
  });

  it("says that the style was adjusted and refuses a color too light for paper", async () => {
    const user = userEvent.setup();
    await openEditor(designed());
    await user.click(screen.getByRole("button", { name: "Outra cor" }));
    const code = await screen.findByRole("textbox", { name: "Código da cor" });
    fireEvent.change(code, { target: { value: "#FFEE00" } });
    await user.click(screen.getByRole("button", { name: "Usar esta cor" }));
    expect(screen.getByText("Esta cor é clara demais para ler no papel. Escolha uma cor mais escura.")).toBeInTheDocument();
    fireEvent.change(code, { target: { value: "verde" } });
    await user.click(screen.getByRole("button", { name: "Usar esta cor" }));
    expect(screen.getByText("Escreva a cor como #1F6B3A.")).toBeInTheDocument();
    fireEvent.change(code, { target: { value: "#224466" } });
    await user.click(screen.getByRole("button", { name: "Usar esta cor" }));
    expect(await screen.findByText("Estilo ajustado")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Voltar ao estilo Clássico" }));
    expect(screen.queryByText("Estilo ajustado")).not.toBeInTheDocument();
  });

  it("adds a header from the page and a footer from Inserir, typed in their cards", async () => {
    const user = userEvent.setup();
    const { saves } = await openEditor(designed());
    await user.click(screen.getByRole("button", { name: "Adicionar cabeçalho" }));
    const title = await screen.findByRole("textbox", { name: "Título" });
    expect(title).toHaveValue("Contrato de compra de grãos");
    fireEvent.change(title, { target: { value: "" } });
    expect(screen.getByText("Escreva o título do cabeçalho.")).toBeInTheDocument();
    fireEvent.change(title, { target: { value: "CONTRATO DE COMPRA" } });
    expect(screen.getByRole("button", { name: "Cabeçalho: CONTRATO DE COMPRA" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Inserir" }));
    await user.click(await screen.findByRole("menuitem", { name: "Rodapé" }));
    await user.click(await screen.findByRole("checkbox", { name: "Endereço" }));
    await waitFor(
      () =>
        expect(lastDefinition(saves)).toMatchObject({
          header: { logo: { source: "none" }, title: "CONTRATO DE COMPRA", subtitle: null },
          footer: { company: ["name", "document", "address"], text: null },
        }),
      { timeout: 8000 },
    );
  });

  it("asks once before a draft of the old layout changes, and Cancelar leaves it as it was", async () => {
    const user = userEvent.setup();
    const calls = serveConversion();
    const { saves } = await openEditor(aDefinition());
    await user.click(screen.getByRole("radio", { name: "Moderno: Azul, Liberation Sans" }));
    await user.click(within(await screen.findByRole("alertdialog", { name: "Usar o novo visual?" })).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(calls.count).toBe(0);
    await user.click(screen.getByRole("radio", { name: "Moderno: Azul, Liberation Sans" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Continuar" }));
    await waitFor(() => expect(screen.getByRole("radio", { name: "Moderno: Azul, Liberation Sans" })).toBeChecked());
    expect(calls.count).toBe(1);
    expect(screen.getByText("Estas são as páginas como vão sair no PDF.")).toBeInTheDocument();
    await waitFor(() => expect(lastDefinition(saves)).toMatchObject({ format: 2, style: PRESETS.moderno }), { timeout: 8000 });
    await user.click(screen.getByRole("button", { name: "Voltar a editar" }));
    await user.click(screen.getByRole("button", { name: "Desfazer" }));
    await waitFor(() => expect(lastDefinition(saves).format).toBe(1), { timeout: 8000 });
    expect(lastDefinition(saves)).not.toHaveProperty("style");
  });

  it("draws where each page ends and swaps the sheet for the printed pages", async () => {
    const user = userEvent.setup();
    const { editor } = await openEditor(designed(), previewOf({ page_count: 2, page_starts: ["body.0", "body.1"] }));
    await waitFor(() => expect(within(editor).getByText("A página 2 começa por aqui")).toHaveAttribute("aria-hidden", "true"));
    expect(screen.getByText("2 páginas")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Ver como imprime" }));
    expect(screen.getByText("Estas são as páginas como vão sair no PDF.")).toBeInTheDocument();
    expect(screen.getByText("Volte a editar para mudar o texto.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Inserir variável" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Voltar a editar" }));
    expect(screen.getByRole("textbox", { name: "Texto do documento" })).toBe(editor);
  });

  it("goes to the field of a problem of the header", async () => {
    const user = userEvent.setup();
    server.use(
      http.post(url("/printable-forms/templates/:id/publish"), () =>
        HttpResponse.json(errorJson("invalid", "O modelo tem itens incompletos.", { details: [{ path: "header.title", message: "Escreva o título do cabeçalho." }] }), { status: 422 }),
      ),
    );
    await openEditor(designed({ header: { logo: { source: "none" }, title: "", subtitle: null } }));
    await user.click(screen.getByRole("button", { name: "Ver como imprime" }));
    await user.click(screen.getByRole("button", { name: "Publicar" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Publicar" }));
    await user.click(await screen.findByRole("button", { name: "Cabeçalho: Escreva o título do cabeçalho." }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Título" })).toHaveFocus());
  });

  it("keeps the text to copy after a conflict, without saving", async () => {
    const user = userEvent.setup();
    const { editor } = await openEditor(designed());
    const saves = serveDraftSave(() => HttpResponse.json(errorJson("conflict", "Este rascunho foi alterado por outra pessoa."), { status: 409 }));
    await user.click(screen.getByRole("radio", { name: "Formal: Vinho, Liberation Serif" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Este rascunho mudou" }, { timeout: 8000 });
    await user.click(within(dialog).getByRole("button", { name: "Ver meu texto" }));
    expect(await screen.findByText(/Suas mudanças não estão sendo salvas\./)).toBeInTheDocument();
    expect(editor).toHaveAttribute("contenteditable", "false");
    expect(screen.getByRole("button", { name: "Publicar" })).toBeDisabled();
    expect(saves.count).toBe(1);
  });

  it("reloads the draft when it changed elsewhere and nothing here is unsaved", async () => {
    await openEditor(designed());
    serveTemplate(draftOf(designed({ style: PRESETS.formal }), 5));
    fireEvent.focus(window);
    await waitFor(() => expect(screen.getByRole("radio", { name: "Formal: Vinho, Liberation Serif" })).toBeChecked());
  });

  it("stops and says so when the person can't change templates any more", async () => {
    const user = userEvent.setup();
    const { editor } = await openEditor(designed());
    serveDraftSave(() => HttpResponse.json(errorJson("forbidden", "Sem permissão."), { status: 403 }));
    await user.click(screen.getByRole("radio", { name: "Com linha" }));
    expect(await screen.findByText(/Você não pode mais mudar modelos\./, {}, { timeout: 8000 })).toBeInTheDocument();
    expect(editor).toHaveAttribute("contenteditable", "false");
  });

  it("says that a template comes from a newer version of the system", async () => {
    serveTemplateError(422, "template_newer_format", "Este modelo foi feito em uma versão mais nova do sistema.");
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    expect(await screen.findByRole("heading", { name: "Este modelo foi feito em uma versão mais nova do sistema." })).toBeInTheDocument();
  });

  it("asks before leaving while the text to copy is open", async () => {
    const user = userEvent.setup();
    await openEditor(designed());
    serveDraftSave(() => HttpResponse.json(errorJson("conflict", "Este rascunho foi alterado por outra pessoa."), { status: 409 }));
    await user.click(screen.getByRole("radio", { name: "Com linha" }));
    await user.click(await screen.findByRole("button", { name: "Ver meu texto" }, { timeout: 8000 }));
    const unload = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(unload);
    expect(unload.defaultPrevented).toBe(true);
    await user.click(screen.getAllByRole("link", { name: "Modelos" })[0]);
    expect(await screen.findByRole("alertdialog", { name: "Sair sem salvar?" })).toBeInTheDocument();
  });

  it("brings a deleted clause back after a long title and a long footer were typed", async () => {
    const user = userEvent.setup();
    const { editor } = await openEditor(designed({ header: { logo: { source: "none" }, title: "", subtitle: null }, footer: { company: ["name"], text: null } }));
    fireEvent.keyDown(editor, { key: "a", ctrlKey: true });
    fireEvent.keyDown(editor, { key: "Backspace" });
    expect(editor).not.toHaveTextContent("CONTRATO Nº");
    await user.click(screen.getByRole("button", { name: /^Cabeçalho:/ }));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), "CONTRATO");
    await user.click(screen.getByRole("button", { name: /^Rodapé:/ }));
    await user.type(await screen.findByRole("textbox", { name: "Texto do rodapé (opcional)" }), "Rio Verde");
    for (let step = 0; step < 3; step += 1) await user.click(screen.getByRole("button", { name: "Desfazer" }));
    expect(editor).toHaveTextContent("CONTRATO Nº");
    expect(screen.getByRole("button", { name: "Cabeçalho: (sem título)" })).toBeInTheDocument();
  });

  it("returns the focus to Ajustes when the settings close", async () => {
    const user = userEvent.setup();
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: false, media: query, addEventListener: () => {}, removeEventListener: () => {} }));
    await openEditor(designed());
    await user.click(screen.getByRole("button", { name: "Ajustes" }));
    await screen.findByRole("dialog", { name: "Ajustes" });
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.getByRole("button", { name: "Ajustes" })).toHaveFocus());
    vi.unstubAllGlobals();
  });

  it("changes an empty draft that was never published without a question", async () => {
    const user = userEvent.setup();
    const calls = serveConversion();
    const { saves } = await openEditor(aDefinition({ body: [], signatures: null, free_fields: [] }));
    await user.click(screen.getByRole("tab", { name: "Estilo" }));
    await user.click(screen.getByRole("radio", { name: "Campo: Verde, DejaVu Sans" }));
    await waitFor(() => expect(screen.getByRole("radio", { name: "Campo: Verde, DejaVu Sans" })).toBeChecked());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(calls.count).toBe(1);
    await waitFor(() => expect(lastDefinition(saves)).toMatchObject({ format: 2, style: PRESETS.campo }), { timeout: 8000 });
  });

  it("doesn't take a card's change while an empty draft is converting, and asks when it has signatures", async () => {
    const user = userEvent.setup();
    let answer: () => void = () => undefined;
    const waiting = new Promise<void>((resolve) => {
      answer = resolve;
    });
    let calls = 0;
    server.use(
      http.post(url("/printable-forms/templates/convert-definition"), async ({ request }) => {
        const body = (await request.json()) as { definition: DocumentDefinition };
        calls += 1;
        await waiting;
        return HttpResponse.json({ data: { definition: { ...body.definition, format: 2, style: PRESETS.classico } } });
      }),
    );
    const { saves } = await openEditor(aDefinition({ body: [], signatures: null, free_fields: [] }));
    await user.click(screen.getByRole("button", { name: "Adicionar rodapé" }));
    const company = screen.getByRole("checkbox", { name: "Nome da companhia" });
    expect(company).toBeDisabled();
    await user.click(screen.getByRole("tab", { name: "Estilo" }));
    expect(screen.getByRole("radio", { name: "Campo: Verde, DejaVu Sans" })).toBeDisabled();
    answer();
    await waitFor(() => expect(screen.getByRole("checkbox", { name: "Nome da companhia" })).toBeEnabled());
    await user.type(screen.getByRole("textbox", { name: "Texto do rodapé (opcional)" }), "Rio Verde");
    await waitFor(() => expect(lastDefinition(saves)).toMatchObject({ footer: { company: ["name", "document"], text: "Rio Verde" } }), { timeout: 8000 });
    expect(calls).toBe(1);
  });

  it("asks before converting a draft with no text that has a signature line", async () => {
    const user = userEvent.setup();
    const calls = serveConversion();
    await openEditor(aDefinition({ body: [], free_fields: [], signatures: { lines: [{ label: [{ type: "text", text: "VENDEDOR" }], caption: [] }] } }));
    await user.click(screen.getByRole("tab", { name: "Estilo" }));
    await user.click(screen.getByRole("radio", { name: "Campo: Verde, DejaVu Sans" }));
    expect(await screen.findByRole("alertdialog", { name: "Usar o novo visual?" })).toBeInTheDocument();
    expect(calls.count).toBe(0);
  });

  const text = (value: string) => ({ content: [{ type: "text" as const, text: value }] });
  const twoByTwo: DocumentDefinition["body"][number] = {
    type: "table",
    look: "lines",
    header_row: true,
    columns: [
      { width: 1, align: "left" },
      { width: 2, align: "left" },
    ],
    rows: [
      [text("Item"), text("Valor")],
      [text("Frete"), text("10")],
    ],
  };

  it("inserts a table from the menu and changes it in its card", async () => {
    const user = userEvent.setup();
    const { saves } = await openEditor(designed({ body: [] }));
    await user.click(screen.getByRole("button", { name: "Inserir" }));
    await user.click(await screen.findByRole("menuitem", { name: "Inserir tabela" }));
    const dialog = await screen.findByRole("dialog", { name: "Inserir tabela" });
    const columns = within(dialog).getByRole("textbox", { name: "Colunas" });
    await user.clear(columns);
    await user.type(columns, "7");
    await user.click(within(dialog).getByRole("button", { name: "Inserir" }));
    expect(await within(dialog).findByText("Use de 1 a 6 colunas.")).toBeInTheDocument();
    await user.clear(columns);
    await user.type(columns, "2");
    await user.click(within(dialog).getByRole("button", { name: "Inserir" }));
    const card = await screen.findByRole("region", { name: "Tabela" });
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Texto do documento" })).toHaveFocus());
    await user.click(within(card).getByRole("button", { name: "Adicionar coluna" }));
    const width = within(card).getByRole("textbox", { name: "Coluna 3: largura" });
    await user.clear(width);
    expect(within(card).getByText("Use um número de 1 a 12.")).toBeInTheDocument();
    await user.type(width, "2");
    expect(within(card).getByText("50% da linha")).toBeInTheDocument();
    await user.click(within(card).getByRole("radio", { name: "Grade" }));
    await user.click(within(card).getByRole("switch", { name: "Primeira linha é cabeçalho" }));
    await waitFor(
      () => expect(lastDefinition(saves).body[0]).toMatchObject({ type: "table", look: "grid", header_row: false, columns: [{ width: 1 }, { width: 1 }, { width: 2 }] }),
      { timeout: 8000 },
    );
    expect(screen.getByRole("combobox", { name: "Estilo do texto" })).toBeDisabled();
  });

  it("removes a table and brings it back from the toast", async () => {
    const user = userEvent.setup();
    const success = vi.spyOn(notify, "success");
    const { editor } = await openEditor(designed({ body: [twoByTwo] }));
    await user.click(within(await screen.findByRole("region", { name: "Tabela" })).getByRole("button", { name: "Remover tabela" }));
    expect(within(editor).queryByRole("table")).not.toBeInTheDocument();
    expect(success).toHaveBeenCalledWith("Tabela removida.", expect.anything());
    act(() => success.mock.lastCall?.[1]?.action?.onClick());
    expect(within(editor).getByRole("columnheader", { name: "Item" })).toBeInTheDocument();
  });

  it("inserts the quadro resumo of a contract", async () => {
    const user = userEvent.setup();
    const success = vi.spyOn(notify, "success");
    const { saves } = await openEditor(designed());
    await user.click(screen.getByRole("button", { name: "Inserir" }));
    await user.click(await screen.findByRole("menuitem", { name: "Inserir quadro resumo" }));
    expect(success).toHaveBeenCalledWith("Quadro resumo inserido.");
    await waitFor(() => expect(lastDefinition(saves).body[0]).toMatchObject({ type: "table", rows: expect.objectContaining({ length: 10 }) }), { timeout: 8000 });
  });

  it("offers no quadro resumo without a contract", async () => {
    const user = userEvent.setup();
    await openEditor(designed({ data_source: "none", partner_role: null }));
    await user.click(screen.getByRole("button", { name: "Inserir" }));
    const item = await screen.findByRole("menuitem", { name: /Inserir quadro resumo/ });
    expect(item).toHaveAttribute("aria-disabled", "true");
    expect(item).toHaveTextContent("O quadro resumo usa os dados de um contrato.");
  });

  it("sets the look of every table with a ready-made style", async () => {
    const user = userEvent.setup();
    const { saves } = await openEditor(designed({ body: [twoByTwo] }));
    await user.click(screen.getByRole("radio", { name: "Formal: Vinho, Liberation Serif" }));
    await waitFor(() => expect(lastDefinition(saves)).toMatchObject({ style: PRESETS.formal, body: [{ look: "grid" }] }), { timeout: 8000 });
    expect(screen.queryByText("Estilo ajustado")).not.toBeInTheDocument();
    await user.click(within(screen.getByRole("region", { name: "Tabela" })).getByRole("radio", { name: "Faixas" }));
    expect(screen.getByText("Estilo ajustado")).toBeInTheDocument();
  });

  it("asks for the new look before a table, and one Desfazer takes both back", async () => {
    const user = userEvent.setup();
    const success = vi.spyOn(notify, "success");
    serveConversion();
    const { editor, saves } = await openEditor(aDefinition());
    await user.click(screen.getByRole("button", { name: "Inserir" }));
    await user.click(await screen.findByRole("menuitem", { name: "Inserir quadro resumo" }));
    await user.click(within(await screen.findByRole("alertdialog", { name: "Usar o novo visual?" })).getByRole("button", { name: "Continuar" }));
    expect(await within(editor).findByRole("table")).toBeInTheDocument();
    expect(success).toHaveBeenCalledWith("Modelo no novo visual.", expect.anything());
    act(() => success.mock.lastCall?.[1]?.action?.onClick());
    expect(within(editor).queryByRole("table")).not.toBeInTheDocument();
    await waitFor(() => expect(lastDefinition(saves)).toMatchObject({ format: 1 }), { timeout: 8000 });
  });

  it("pastes a table from the web as a table and says what was left out", async () => {
    const { editor } = await openEditor(designed({ body: [] }));
    const html = `<table>${`<tr><td style="color: red">Soja</td><td>10</td></tr>`.repeat(61)}</table>`;
    fireEvent.paste(editor, { clipboardData: { getData: (type: string) => (type === "text/html" ? html : ""), files: [], items: [] } });
    expect(within(editor).getAllByRole("row")).toHaveLength(60);
    expect(
      await screen.findByText(
        "A tabela colada passou do limite. Confira as últimas linhas e colunas. Colado só com o texto e as tabelas. Fontes, cores e imagens ficaram de fora.",
      ),
    ).toBeInTheDocument();
  });

  it("says only once that a pasted table passed the limit", async () => {
    const { editor } = await openEditor(designed({ body: [] }));
    const html = `<table>${"<tr><td>Soja</td><td>10</td></tr>".repeat(61)}</table>`;
    fireEvent.paste(editor, { clipboardData: { getData: (type: string) => (type === "text/html" ? html : ""), files: [], items: [] } });
    const notice = /A tabela colada passou do limite/;
    expect(await screen.findByText(notice)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Fechar" }));
    expect(screen.queryByText(notice)).not.toBeInTheDocument();
    vi.stubGlobal("ClipboardEvent", Event);
    document.elementFromPoint = () => editor;
    const drop = Object.assign(new Event("drop", { bubbles: true, cancelable: true }), {
      clientX: 0,
      clientY: 0,
      dataTransfer: { files: [], getData: (type: string) => (type === "text/plain" ? "Milho" : "") },
    });
    fireEvent(editor, drop);
    await act(() => new Promise((resolve) => setTimeout(resolve, 20)));
    vi.unstubAllGlobals();
    expect(editor).toHaveTextContent("Milho");
    expect(screen.queryByText(notice)).not.toBeInTheDocument();
  });

  it("shows a block it doesn't know as a fixed box, moves it and takes it out only by its button", async () => {
    const user = userEvent.setup();
    const success = vi.spyOn(notify, "success");
    const image = { type: "chart", source: "x" } as unknown as DocumentDefinition["body"][number];
    const { editor, saves } = await openEditor(designed({ body: [...aDefinition().body, image] }));
    const box = within(editor).getByRole("group", { name: "Este trecho ainda não pode ser editado aqui." });
    await user.click(within(box).getByRole("button", { name: "Mover para cima" }));
    expect(within(editor).getByRole("button", { name: "Mover para cima" })).toHaveFocus();
    await waitFor(() => expect(lastDefinition(saves).body.at(-2)).toEqual(image), { timeout: 8000 });
    editor.focus();
    fireEvent.keyDown(editor, { key: "Backspace", keyCode: 8 });
    expect(within(editor).getByRole("button", { name: "Remover trecho" })).toBeInTheDocument();
    expect(await screen.findByText(/ele ficou no lugar/)).toBeInTheDocument();
    await user.click(within(editor).getByRole("button", { name: "Remover trecho" }));
    expect(within(editor).queryByRole("button", { name: "Remover trecho" })).not.toBeInTheDocument();
    expect(success).toHaveBeenCalledWith("Trecho removido.", expect.anything());
    act(() => success.mock.lastCall?.[1]?.action?.onClick());
    expect(within(editor).getByRole("button", { name: "Remover trecho" })).toBeInTheDocument();
  });

  it("opens with the cursor in the text and says only what a refused paste left", async () => {
    const unknown = { type: "chart" } as unknown as DocumentDefinition["body"][number];
    const { editor } = await openEditor(designed({ body: [unknown, ...aDefinition().body] }));
    expect(editor.querySelector(".ProseMirror-selectednode")).toBeNull();
    fireEvent.keyDown(editor, { key: "a", ctrlKey: true });
    const html = '<p>Novo <img src="x.png"></p>';
    fireEvent.paste(editor, { clipboardData: { getData: (type: string) => (type === "text/html" ? html : ""), files: [], items: [] } });
    expect(await screen.findByText(/ele ficou no lugar/)).toBeInTheDocument();
    await act(() => new Promise((resolve) => setTimeout(resolve, 20)));
    expect(screen.queryByText(/Colado só/)).not.toBeInTheDocument();
    expect(within(editor).getByRole("button", { name: "Remover trecho" })).toBeInTheDocument();
  });

  it("keeps the focus on the button that removed the row before the last one", async () => {
    const user = userEvent.setup();
    const { editor } = await openEditor(designed({ body: [twoByTwo] }));
    const remove = within(await screen.findByRole("region", { name: "Tabela" })).getByRole("button", { name: "Remover linha" });
    await user.click(remove);
    expect(remove).toHaveFocus();
    expect(remove).toHaveAttribute("aria-disabled", "true");
    await user.click(remove);
    expect(within(editor).getAllByRole("row")).toHaveLength(1);
  });

  it("shows the notices of the preview without holding the publishing", async () => {
    const message = "Um CNPJ com letras ocupa duas linhas na coluna de CPF/CNPJ. Para evitar, aumente a largura.";
    await openEditor(designed(), previewOf({ warnings: [{ path: "body.0.rows.0.0.content.0", message }, { path: "body.0.rows.1.0.content.0", message }] }));
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Publicar" })).toBeEnabled();
  });

  it("goes from a narrow column's problem to its width", async () => {
    const user = userEvent.setup();
    await openEditor(designed({ body: [...aDefinition().body, twoByTwo] }));
    const at = aDefinition().body.length;
    server.use(
      http.post(url(`/printable-forms/templates/${TEMPLATE_ID}/publish`), () =>
        HttpResponse.json(errorJson("validation_error", "Corrija o modelo.", { details: [{ path: `body.${at}.rows.1.1.content.0`, message: "Coluna estreita demais para Valor. Aumente a largura." }] }), { status: 422 }),
      ),
    );
    await user.click(screen.getByRole("button", { name: "Publicar" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Publicar" }));
    await user.click(await screen.findByRole("button", { name: /Coluna estreita demais para Valor/ }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Coluna 2: largura" })).toHaveFocus());
  });
});
