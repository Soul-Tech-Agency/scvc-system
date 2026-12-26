import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError, networkError } from "@/lib/api/api-error";
import { uploadWithProgress } from "@/lib/api/upload";
import { readImageSize } from "@/lib/image-size";
import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import type { DocumentDefinition, ImageBlock } from "../../api/types";
import { PRESETS } from "../../lib/design";
import { LIMITS, TEMPLATE_ID, aDefinition, aTemplate, anImage } from "../../test/factories";
import { MANAGER, errorJson, previewOf, renderForms, serveBasics, serveBuilderPreview, serveDraftSave, serveImages, serveTemplate, url } from "../../test/helpers";
import { DocumentEditorPage } from "../workbench/document-editor-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("@/lib/api/upload", async (original) => ({ ...(await original<typeof import("@/lib/api/upload")>()), uploadWithProgress: vi.fn() }));
vi.mock("@/lib/image-size", () => ({ readImageSize: vi.fn() }));
vi.setConfig({ testTimeout: 60_000 });

const upload = vi.mocked(uploadWithProgress);
const FRONT = anImage();
const SILO = anImage({ id: "0193a000-0000-7000-8000-000000000602", name: "Silo" });
const MARK = anImage({ id: "0193a000-0000-7000-8000-000000000603", name: "Marca", purpose: "logo", width_px: 600, height_px: 200 });
const FILE = new File(["x"], "Fachada nova.jpg", { type: "image/jpeg" });
const NOT_FOUND = "Imagem não encontrada. Envie a imagem de novo.";

const designed = (overrides: Partial<DocumentDefinition> = {}) => aDefinition({ format: 2, style: PRESETS.classico, ...overrides });
const draftOf = (definition: DocumentDefinition, rowVersion = 1) => aTemplate({ draft: { number: 1, row_version: rowVersion, updated_at: "", definition } });
const block = (image_id: string): ImageBlock => ({ type: "image", image_id, width_mm: 60, align: "left" });

beforeEach(() => {
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
  resetNavigation();
  upload.mockReset();
  vi.mocked(readImageSize).mockReset().mockResolvedValue({ width: 800, height: 450 });
  vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:image");
  vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
  serveBasics();
  server.use(http.get(url("/printable-forms/limits"), () => HttpResponse.json({ data: { ...LIMITS, designed_format: true } })));
});

async function openEditor(definition: DocumentDefinition, options: Partial<Parameters<typeof renderForms>[1]> = {}) {
  serveTemplate(draftOf(definition));
  const saves = serveDraftSave(() => draftOf(definition, 2));
  serveBuilderPreview(previewOf());
  renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER, ...options });
  const editor = await screen.findByRole("textbox", { name: "Texto do documento" });
  return { editor, saves };
}

const lastDefinition = (saves: { bodies: unknown[] }) => (saves.bodies.at(-1) as { definition: DocumentDefinition } | undefined)?.definition;

async function openInsert(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole("button", { name: "Inserir" }));
  await user.click(await screen.findByRole("menuitem", { name: "Inserir imagem" }));
  return within(await screen.findByRole("dialog", { name: "Inserir imagem" }));
}

async function insertFront(user: ReturnType<typeof userEvent.setup>) {
  const dialog = await openInsert(user);
  await user.click(dialog.getByRole("tab", { name: "Imagens já enviadas" }));
  await user.click(await dialog.findByRole("radio", { name: "Fachada" }));
  await user.click(dialog.getByRole("button", { name: "Usar esta imagem" }));
  await screen.findByRole("region", { name: "Imagem" });
}

function refuseImages(path: string) {
  serveBuilderPreview(() => HttpResponse.json(errorJson("invalid", "Confira o modelo.", { details: [{ path, message: NOT_FOUND }] }), { status: 422 }));
}

describe("images in the designed editor", () => {
  it("sends an image with its name, puts it in the text and changes it in its card", async () => {
    const user = userEvent.setup();
    const success = vi.spyOn(notify, "success");
    const library = serveImages([]);
    upload.mockImplementation(async () => {
      library.images = [FRONT];
      return { data: FRONT };
    });
    const { editor, saves } = await openEditor(designed());
    const dialog = await openInsert(user);
    await user.click(dialog.getByRole("button", { name: "Enviar e inserir" }));
    expect(dialog.getByText("Envie uma imagem PNG ou JPEG.")).toBeInTheDocument();
    await user.upload(dialog.getByLabelText("Escolher arquivo"), FILE);
    const name = dialog.getByRole("textbox", { name: "Nome da imagem" });
    await waitFor(() => expect(name).toHaveValue("Fachada nova"));
    await user.clear(name);
    await user.click(dialog.getByRole("button", { name: "Enviar e inserir" }));
    expect(name).toHaveAccessibleDescription(/Escreva o nome da imagem\./);
    await user.type(name, "Fachada");
    await user.click(dialog.getByRole("button", { name: "Enviar e inserir" }));
    expect(await within(editor).findByRole("img", { name: "Fachada" })).toBeInTheDocument();
    expect(upload).toHaveBeenCalledWith("/printable-forms/images", FILE, expect.objectContaining({ parts: [["name", "Fachada"], ["purpose", "image"]] }));
    expect(success).toHaveBeenCalledWith("Imagem enviada.");
    const card = within(await screen.findByRole("region", { name: "Imagem" }));
    const width = card.getByRole("textbox", { name: "Largura (mm)" });
    fireEvent.change(width, { target: { value: "200" } });
    expect(card.getByText("A largura da imagem deve ficar entre 10 e 160 mm.")).toBeInTheDocument();
    await user.click(card.getByRole("button", { name: "Largura toda" }));
    expect(width).toHaveValue("160");
    await user.click(card.getByRole("radio", { name: "Direita" }));
    await user.click(card.getByRole("button", { name: "Mover para cima" }));
    await waitFor(() => expect(lastDefinition(saves)?.body[1]).toEqual({ type: "image", image_id: FRONT.id, width_mm: 160, align: "right" }), { timeout: 8000 });
    await user.click(card.getByRole("button", { name: "Remover imagem do documento" }));
    expect(within(editor).queryByRole("img", { name: "Fachada" })).not.toBeInTheDocument();
    act(() => success.mock.lastCall?.[1]?.action?.onClick());
    expect(await within(editor).findByRole("img", { name: "Fachada" })).toBeInTheDocument();
  });

  it("keeps the file and the name when the sending fails, and stops at the company's limit", async () => {
    const user = userEvent.setup();
    serveImages([]);
    await openEditor(designed());
    const dialog = await openInsert(user);
    await user.upload(dialog.getByLabelText("Escolher arquivo"), FILE);
    upload.mockRejectedValueOnce(networkError());
    await user.click(await dialog.findByRole("button", { name: "Enviar e inserir" }));
    const again = await dialog.findByRole("button", { name: "Tentar de novo" });
    expect(dialog.getByRole("textbox", { name: "Nome da imagem" })).toHaveValue("Fachada nova");
    const full = "A companhia já tem o máximo de 200 imagens de modelos. Use uma das já enviadas ou exclua uma que nenhum modelo usa.";
    upload.mockRejectedValueOnce(new ApiError({ status: 422, code: "invalid", message: full, field: "file" }));
    await user.click(again);
    expect(await dialog.findByText(full)).toBeInTheDocument();
    expect(dialog.getByLabelText("Trocar arquivo")).toBeDisabled();
  });

  it("finds an image already sent and puts it in the text", async () => {
    const user = userEvent.setup();
    serveImages([FRONT, SILO, MARK]);
    const { editor } = await openEditor(designed());
    const dialog = await openInsert(user);
    await user.click(dialog.getByRole("tab", { name: "Imagens já enviadas" }));
    expect(await dialog.findAllByRole("radio")).toHaveLength(2);
    await user.type(dialog.getByRole("searchbox", { name: "Buscar imagem" }), "xyz");
    expect(dialog.getByText("Nenhuma imagem com esse nome.")).toBeInTheDocument();
    await user.clear(dialog.getByRole("searchbox", { name: "Buscar imagem" }));
    await user.type(dialog.getByRole("searchbox", { name: "Buscar imagem" }), "SILO");
    await user.click(dialog.getByRole("radio", { name: "Silo" }));
    await user.click(dialog.getByRole("button", { name: "Usar esta imagem" }));
    expect(await within(editor).findByRole("img", { name: "Silo" })).toBeInTheDocument();
  });

  it("deletes from the library and explains an image in use", async () => {
    const user = userEvent.setup();
    const success = vi.spyOn(notify, "success");
    serveImages([FRONT, SILO], { inUse: [FRONT.id] });
    await openEditor(designed());
    const dialog = await openInsert(user);
    await user.click(dialog.getByRole("tab", { name: "Imagens já enviadas" }));
    const remove = async (name: string) => {
      await user.click(await dialog.findByRole("button", { name: `Mais ações de ${name}` }));
      await user.click(await screen.findByRole("menuitem", { name: "Excluir imagem" }));
      const confirm = within(await screen.findByRole("alertdialog", { name: `Excluir imagem ${name}?` }));
      await user.click(confirm.getByRole("button", { name: "Excluir" }));
      return confirm;
    };
    const refused = await remove("Fachada");
    expect(await refused.findByText("Esta imagem está em um modelo e não pode ser excluída.")).toBeInTheDocument();
    await user.click(refused.getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await remove("Silo");
    await waitFor(() => expect(dialog.queryByRole("radio", { name: "Silo" })).not.toBeInTheDocument());
    expect(success).toHaveBeenCalledWith("Imagem excluída.");
  });

  it("offers another image where one was deleted", async () => {
    const user = userEvent.setup();
    serveImages([SILO], { missing: [FRONT.id] });
    const { editor, saves } = await openEditor(designed({ body: [...aDefinition().body, block(FRONT.id)] }));
    expect(await within(editor).findByText(NOT_FOUND)).toBeInTheDocument();
    await user.click(within(editor).getByRole("button", { name: "Trocar imagem" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Trocar imagem" }));
    await user.click(dialog.getByRole("tab", { name: "Imagens já enviadas" }));
    await user.click(await dialog.findByRole("radio", { name: "Silo" }));
    await user.click(dialog.getByRole("button", { name: "Usar esta imagem" }));
    await waitFor(() => expect(lastDefinition(saves)?.body.at(-1)).toEqual(block(SILO.id)), { timeout: 8000 });
    expect(within(editor).queryByText(NOT_FOUND)).not.toBeInTheDocument();
  });

  it("says beside the image what the server refused, and leads to it", async () => {
    const user = userEvent.setup();
    serveImages([FRONT]);
    serveTemplate(draftOf(designed({ body: [...aDefinition().body, block(FRONT.id)] })));
    serveDraftSave(() => draftOf(designed(), 2));
    refuseImages("body.2.image_id");
    server.use(
      http.post(url("/printable-forms/templates/:id/publish"), () =>
        HttpResponse.json(errorJson("invalid", "Confira o modelo.", { details: [{ path: "body.2.image_id", message: NOT_FOUND }] }), { status: 422 }),
      ),
    );
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    const editor = await screen.findByRole("textbox", { name: "Texto do documento" });
    expect(await within(editor).findByText(NOT_FOUND)).toBeInTheDocument();
    expect(await within(editor).findByRole("img", { name: "Fachada" })).toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: "Ir à imagem" }));
    expect(await screen.findByRole("region", { name: "Imagem" })).toHaveTextContent(NOT_FOUND);
    await user.click(screen.getByRole("button", { name: "Publicar" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Publicar" }));
    await user.click(await screen.findByRole("button", { name: `Imagem Fachada: ${NOT_FOUND}` }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Largura (mm)" })).toHaveFocus());
  });

  it("asks for the thumbnail again after the image was deleted", async () => {
    const user = userEvent.setup();
    const missing: string[] = [];
    serveImages([FRONT], { missing });
    const { editor } = await openEditor(designed());
    await insertFront(user);
    await user.click(within(await screen.findByRole("region", { name: "Imagem" })).getByRole("button", { name: "Remover imagem do documento" }));
    const dialog = await openInsert(user);
    await user.click(dialog.getByRole("tab", { name: "Imagens já enviadas" }));
    await user.click(await dialog.findByRole("button", { name: "Mais ações de Fachada" }));
    await user.click(await screen.findByRole("menuitem", { name: "Excluir imagem" }));
    missing.push(FRONT.id);
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Excluir" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(dialog.queryByRole("radio", { name: "Fachada" })).not.toBeInTheDocument());
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: "Desfazer" }));
    expect(await within(editor).findByText(NOT_FOUND)).toBeInTheDocument();
  });

  it("keeps the region of the image's problem in the page before there is one", async () => {
    const user = userEvent.setup();
    serveImages([FRONT]);
    await openEditor(designed());
    await screen.findByText("1 página");
    const regions = screen.getAllByRole("status");
    refuseImages("body.2.image_id");
    await insertFront(user);
    const go = await screen.findByRole("button", { name: "Ir à imagem" }, { timeout: 8000 });
    expect(regions).toContain(go.closest('[role="status"]'));
  });

  it.each([
    ["copied and pasted", '<div data-document-image="center" data-pm-slice="0 0 []"></div>'],
    ["replaced by a picture from elsewhere", '<img src="https://example.com/a.png">'],
  ])("keeps the selected image when it is %s", async (_name, html) => {
    const user = userEvent.setup();
    serveImages([FRONT]);
    const { editor } = await openEditor(designed());
    await insertFront(user);
    const clipboardData = { getData: (type: string) => (type === "text/html" ? html : ""), setData: () => undefined, clearData: () => undefined, files: [], items: [] };
    fireEvent.copy(editor, { clipboardData });
    fireEvent.paste(editor, { clipboardData });
    await act(() => new Promise((resolve) => setTimeout(resolve, 20)));
    expect(screen.queryByText(/Colado só/)).not.toBeInTheDocument();
    fireEvent.cut(editor, { clipboardData });
    expect(await screen.findByText("Para tirar, use Remover imagem do documento.")).toBeInTheDocument();
    expect(within(editor).getByRole("img", { name: "Fachada" })).toBeInTheDocument();
    fireEvent.keyDown(editor, { key: "Delete", keyCode: 46 });
    expect(within(editor).queryByRole("img", { name: "Fachada" })).not.toBeInTheDocument();
  });

  it("puts a variable after the selected image", async () => {
    const user = userEvent.setup();
    serveImages([FRONT]);
    const { editor, saves } = await openEditor(designed());
    await insertFront(user);
    await user.click(screen.getByRole("button", { name: "Inserir variável" }));
    await user.click((await screen.findAllByRole("option"))[0]);
    const after = [expect.objectContaining({ type: "image" }), expect.objectContaining({ type: "paragraph", content: [expect.objectContaining({ type: "variable" })] })];
    await waitFor(() => expect(lastDefinition(saves)?.body).toEqual([...aDefinition().body, ...after]), { timeout: 8000 });
    expect(within(editor).getByRole("img", { name: "Fachada" })).toBeInTheDocument();
  });

  it("follows the server's limits of images", async () => {
    const user = userEvent.setup();
    serveImages([FRONT]);
    const images = { ...LIMITS.designed, images: 1, image_width_mm: { min: 20, max: 120 } };
    server.use(http.get(url("/printable-forms/limits"), () => HttpResponse.json({ data: { ...LIMITS, designed: images, designed_format: true } })));
    await openEditor(designed());
    await insertFront(user);
    const card = within(screen.getByRole("region", { name: "Imagem" }));
    await user.click(card.getByRole("button", { name: "Largura toda" }));
    const width = card.getByRole("textbox", { name: "Largura (mm)" });
    expect(width).toHaveValue("120");
    fireEvent.change(width, { target: { value: "15" } });
    expect(card.getByText("A largura da imagem deve ficar entre 20 e 120 mm.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Inserir" }));
    expect(await screen.findByRole("menuitem", { name: /O documento pode ter no máximo 1 imagens\./ })).toHaveAttribute("aria-disabled", "true");
  });

  it.each(["images", "image_width_mm"] as const)("offers no new image when the server's limits come without %s", async (missing) => {
    const user = userEvent.setup();
    serveImages([FRONT]);
    const limits = { ...LIMITS.designed, [missing]: undefined };
    server.use(http.get(url("/printable-forms/limits"), () => HttpResponse.json({ data: { ...LIMITS, designed: limits, designed_format: true } })));
    serveTemplate(draftOf(designed({ body: [...aDefinition().body, block(FRONT.id)] })));
    refuseImages("body.2.image_id");
    renderForms(<DocumentEditorPage id={TEMPLATE_ID} />, { membership: MANAGER });
    const editor = await screen.findByRole("textbox", { name: "Texto do documento" });
    await user.click(await screen.findByRole("button", { name: "Ir à imagem" }));
    await waitFor(() => expect(editor.querySelector(".ProseMirror-selectednode")).not.toBeNull());
    expect(screen.queryByRole("region", { name: "Imagem" }) === null).toBe(missing === "image_width_mm");
    await user.click(screen.getByRole("button", { name: "Inserir" }));
    expect(await screen.findByRole("menuitem", { name: "Inserir tabela" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: /Inserir imagem/ })).not.toBeInTheDocument();
  });

  it("takes no more than 10 images", async () => {
    const user = userEvent.setup();
    serveImages([FRONT]);
    await openEditor(designed({ body: Array.from({ length: 10 }, () => block(FRONT.id)) }));
    await user.click(screen.getByRole("button", { name: "Inserir" }));
    expect(await screen.findByRole("menuitem", { name: /O documento pode ter no máximo 10 imagens\./ })).toHaveAttribute("aria-disabled", "true");
  });
});

describe("the header's logo", () => {
  const header = { logo: { source: "none" as const }, title: "CONTRATO", subtitle: null };

  it("chooses the template's logo from the library of logos", async () => {
    const user = userEvent.setup();
    serveImages([FRONT, MARK]);
    const { saves } = await openEditor(designed({ header }));
    await user.click(screen.getByRole("button", { name: "Cabeçalho: CONTRATO" }));
    await user.click(await screen.findByRole("radio", { name: "Logotipo do modelo" }));
    expect(screen.getByText("Escolha ou envie o logotipo do modelo.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Escolher entre os já enviados" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Escolher logotipo" }));
    await user.click(await dialog.findByRole("radio", { name: "Marca" }));
    await user.click(dialog.getByRole("button", { name: "Usar este logotipo" }));
    await waitFor(() => expect(lastDefinition(saves)?.header?.logo).toEqual({ source: "template", logo_id: MARK.id }), { timeout: 8000 });
    expect(await screen.findByRole("button", { name: "Trocar logotipo" })).toBeInTheDocument();
    expect(screen.queryByText("Escolha ou envie o logotipo do modelo.")).not.toBeInTheDocument();
  });

  it("leads to the company's page when the company has no logo", async () => {
    const user = userEvent.setup();
    await openEditor(designed({ header: { ...header, logo: { source: "company" } } }), {
      membership: { ...MANAGER, permissions: [...MANAGER.permissions, "company:update"] },
    });
    await user.click(screen.getByRole("button", { name: "Cabeçalho: CONTRATO" }));
    expect(await screen.findByText("A companhia não tem logotipo.")).toBeInTheDocument();
    expect(screen.getByRole("radiogroup", { name: "Logotipo" })).toHaveAccessibleDescription("O logotipo sai com no máximo 45 × 18 mm, sem perder a proporção.");
    expect(screen.getByRole("link", { name: "Abrir os dados da companhia" })).toHaveAttribute("href", "/companhia#logotipo");
  });

  it("starts a new header with the company's logo when there is one", async () => {
    const user = userEvent.setup();
    server.use(http.get(url("/company/logo"), () => new HttpResponse("logo", { headers: { "Content-Type": "image/png" } })));
    const { saves } = await openEditor(designed(), { logo: { media_type: "image/png", width_px: 480, height_px: 160, updated_at: "2026-12-20T12:00:00Z" } });
    await user.click(screen.getByRole("button", { name: "Adicionar cabeçalho" }));
    expect(await screen.findByRole("radio", { name: "Logotipo da companhia" })).toBeChecked();
    await waitFor(() => expect(lastDefinition(saves)?.header?.logo).toEqual({ source: "company" }), { timeout: 8000 });
    await waitFor(() => expect(document.querySelector('[data-page-part="header"] img')).toHaveAttribute("src", "blob:image"));
  });
});
