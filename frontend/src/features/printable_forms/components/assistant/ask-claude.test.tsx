import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import type { DocumentDefinition, Template } from "../../api/types";
import { PRESETS } from "../../lib/design";
import { LIMITS, TEMPLATE_ID, aDefinition, aTemplate } from "../../test/factories";
import { MANAGER, errorJson, renderForms, serveBasics, serveBuilderPreview, serveDraftSave, serveTemplate, serveTemplateError, url } from "../../test/helpers";
import { DocumentEditorPage } from "../workbench/document-editor-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 60_000 });

const COMPANY_ID = "01960000-0000-7000-8000-0000000000c1";
const MARK = "Este rascunho tem mudanças feitas pelo Claude. Confira as páginas antes de publicar.";
const FORMAL = "Formal: Vinho, Liberation Serif";
const NAME = "Contrato de compra de grãos";

const designed = (overrides: Partial<DocumentDefinition> = {}) => aDefinition({ format: 2, style: PRESETS.classico, ...overrides });
const draftOf = (definition: DocumentDefinition, rowVersion = 1, edited_by_assistant = false, overrides: Partial<Template> = {}) =>
  aTemplate({ draft: { number: 1, row_version: rowVersion, updated_at: "", definition, edited_by_assistant }, ...overrides });
const byClaude = () => draftOf(designed({ style: PRESETS.formal }), 5, true);

function serveConnection(connected = true) {
  const companies = connected ? [{ company_id: COMPANY_ID, removed_at: null }] : [];
  server.use(
    http.get(url("/assistant-connections"), () =>
      HttpResponse.json({ data: [{ id: "k1", revoked_at: null, companies }], meta: { total: 1, page: 1, per_page: 100 }, connector_url: null }),
    ),
  );
}

beforeEach(() => {
  vi.restoreAllMocks();
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
  Element.prototype.scrollIntoView = () => undefined;
  resetNavigation();
  serveBasics();
  serveConnection();
  serveBuilderPreview();
  server.use(http.get(url("/printable-forms/limits"), () => HttpResponse.json({ data: { ...LIMITS, designed_format: true } })));
});

async function openEditor(template: Template = draftOf(designed()), assistant = true) {
  serveTemplate(template);
  const saves = serveDraftSave((body) => draftOf((body as { definition: DocumentDefinition }).definition, 2, template.draft?.edited_by_assistant));
  renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER, assistant });
  await screen.findByRole("textbox", { name: "Texto do documento" });
  return saves;
}

const style = (name: string) => screen.getByRole("radio", { name });
const ask = () => screen.queryByRole("button", { name: "Pedir ao Claude" });

describe("Pedir ao Claude", () => {
  it("saves the draft before it offers Claude, copies the whole request and puts nothing in the address", async () => {
    const user = userEvent.setup();
    const success = vi.spyOn(notify, "success");
    const saves = await openEditor();
    await user.click(style(FORMAL));
    await user.click(ask()!);
    const box = within(await screen.findByRole("dialog", { name: "Pedir ao Claude" }));
    const link = await box.findByRole("link", { name: "Abrir o Claude (abre em outra aba)" });
    expect(saves.count).toBe(1);
    expect(link).toHaveAttribute("href", "https://claude.ai");
    expect(link).toHaveAttribute("target", "_blank");
    await user.click(box.getByRole("button", { name: `Copiar: No modelo ${NAME}, inclua o quadro resumo.` }));
    expect(await navigator.clipboard.readText()).toBe(`No modelo ${NAME}, inclua o quadro resumo.`);
    expect(success).toHaveBeenCalledWith("Pedido copiado.");
  });

  it("offers no Claude while the draft can't be saved", async () => {
    const user = userEvent.setup();
    await openEditor();
    serveDraftSave(() => HttpResponse.json(errorJson("internal", "Erro."), { status: 500 }));
    await user.click(style(FORMAL));
    await user.click(ask()!);
    const box = within(await screen.findByRole("dialog", { name: "Pedir ao Claude" }));
    expect(await box.findByText("Salve o rascunho antes de pedir a mudança.")).toBeInTheDocument();
    expect(box.getByRole("button", { name: "Abrir o Claude" })).toBeDisabled();
    expect(box.queryByRole("link")).not.toBeInTheDocument();
  });

  it("shows how to connect to a member who isn't connected", async () => {
    const user = userEvent.setup();
    serveConnection(false);
    await openEditor();
    await user.click(ask()!);
    const box = within(await screen.findByRole("dialog", { name: "Pedir ao Claude" }));
    await user.click(await box.findByRole("button", { name: "Abrir o Claude" }));
    expect(await screen.findByRole("dialog", { name: "Conecte o Claude antes" })).toBeInTheDocument();
  });

  it.each([
    ["the assistant is off", draftOf(designed()), false],
    ["the template is archived", draftOf(designed(), 1, false, { archived: true }), true],
  ])("isn't drawn when %s", async (_case, template, assistant) => {
    await openEditor(template, assistant);
    expect(ask()).not.toBeInTheDocument();
  });
});

describe("coming back from Claude", () => {
  it("loads Claude's draft, says so and leads to the printed pages", async () => {
    const success = vi.spyOn(notify, "success");
    await openEditor();
    expect(screen.queryByText(MARK)).not.toBeInTheDocument();
    serveTemplate(byClaude());
    fireEvent.focus(window);
    await waitFor(() => expect(style(FORMAL)).toBeChecked());
    expect(success).toHaveBeenCalledExactlyOnceWith("O Claude mudou este rascunho.", expect.objectContaining({ action: expect.objectContaining({ label: "Ver como imprime" }) }));
    expect(screen.getByText(MARK)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: NAME })).toHaveFocus());
    act(() => success.mock.lastCall?.[1]?.action?.onClick());
    expect(await screen.findByRole("button", { name: "Voltar a editar" })).toBeInTheDocument();
  });

  it("doesn't say Claude changed a draft that already had the mark", async () => {
    const success = vi.spyOn(notify, "success");
    await openEditor(draftOf(designed(), 1, true));
    serveTemplate(byClaude());
    fireEvent.focus(window);
    await waitFor(() => expect(style(FORMAL)).toBeChecked());
    expect(success).toHaveBeenCalledExactlyOnceWith("Rascunho atualizado.", expect.objectContaining({ action: expect.objectContaining({ label: "Ver como imprime" }) }));
  });

  it("keeps the unsaved text when the reload asked in the conflict fails", async () => {
    const user = userEvent.setup();
    const failed = vi.spyOn(notify, "error");
    await openEditor();
    serveDraftSave(() => HttpResponse.json(errorJson("conflict", "Este rascunho foi alterado por outra pessoa."), { status: 409 }));
    await user.click(style(FORMAL));
    const dialog = await screen.findByRole("alertdialog", { name: "Este rascunho mudou" }, { timeout: 8000 });
    serveTemplateError(500, "internal", "Erro interno.");
    await user.click(within(dialog).getByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(failed).toHaveBeenCalledOnce());
    await user.click(within(dialog).getByRole("button", { name: "Ver meu texto" }));
    expect(style(FORMAL)).toBeChecked();
  });

  it("keeps the unsaved text when the save fails and then the background read fails", async () => {
    const user = userEvent.setup();
    await openEditor();
    serveDraftSave(() => HttpResponse.json(errorJson("internal", "Erro interno."), { status: 500 }));
    await user.click(style(FORMAL));
    expect(await screen.findByText("Não salvo", {}, { timeout: 8000 })).toBeInTheDocument();
    const read = vi.fn();
    server.use(
      http.get(url("/printable-forms/templates/:id"), () => {
        read();
        return HttpResponse.json(errorJson("internal", "Erro interno."), { status: 500 });
      }),
    );
    fireEvent(window, new Event("visibilitychange"));
    await waitFor(() => expect(read).toHaveBeenCalled());
    await act(() => new Promise((resolve) => setTimeout(resolve, 100)));
    expect(style(FORMAL)).toBeChecked();
    expect(screen.getByText("Não salvo")).toBeInTheDocument();
  });

  it("asks instead of reloading when something changed here while the draft was read", async () => {
    const user = userEvent.setup();
    await openEditor();
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => (answer = resolve));
    const asked = vi.fn();
    server.use(
      http.get(url("/printable-forms/templates/:id"), async () => {
        asked();
        await waiting;
        return HttpResponse.json({ data: byClaude() });
      }),
    );
    serveDraftSave(() => HttpResponse.json(errorJson("conflict", "Este rascunho foi alterado por outra pessoa."), { status: 409 }));
    fireEvent.focus(window);
    await waitFor(() => expect(asked).toHaveBeenCalled());
    await user.click(style("Com linha"));
    answer();
    const dialog = await screen.findByRole("alertdialog", { name: "Este rascunho mudou" });
    fireEvent.focus(window);
    await act(() => new Promise((resolve) => setTimeout(resolve, 100)));
    await user.click(within(dialog).getByRole("button", { name: "Ver meu texto" }));
    expect(style("Com linha")).toBeChecked();
    expect(style(FORMAL)).not.toBeChecked();
  });

  it("waits for an open window with something typed, and reads the draft when it closes", async () => {
    const user = userEvent.setup();
    await openEditor();
    await user.click(screen.getByRole("button", { name: "Mais ações do modelo" }));
    await user.click(await screen.findByRole("menuitem", { name: "Renomear modelo" }));
    const name = within(await screen.findByRole("dialog")).getByRole("textbox");
    await user.type(name, " novo");
    serveTemplate(byClaude());
    fireEvent.focus(window);
    await act(() => new Promise((resolve) => setTimeout(resolve, 200)));
    expect(name).toHaveValue(`${NAME} novo`);
    await user.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(await screen.findByText(MARK)).toBeInTheDocument();
  });
});

describe("the mark of a draft edited by Claude", () => {
  it("stays in the editor after a save and shows in the publish dialog, with nothing to close it", async () => {
    const user = userEvent.setup();
    const saves = await openEditor(draftOf(designed(), 1, true));
    const alert = screen.getByText(MARK).closest<HTMLElement>("[data-slot=alert]")!;
    expect(within(alert).getAllByRole("button").map((button) => button.textContent)).toEqual(["Ver como imprime"]);
    await user.click(style(FORMAL));
    await user.click(screen.getByRole("button", { name: "Publicar" }));
    const dialog = within(await screen.findByRole("alertdialog"));
    expect(saves.count).toBe(1);
    expect(dialog.getByText(MARK)).toBeInTheDocument();
    expect(dialog.getAllByRole("button").map((button) => button.textContent)).toEqual(["Cancelar", "Publicar"]);
    await user.click(dialog.getByRole("button", { name: "Cancelar" }));
    expect(screen.getByText(MARK)).toBeInTheDocument();
  });
});
