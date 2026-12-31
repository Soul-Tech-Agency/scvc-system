import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { leavePage } from "@/lib/leaving";
import { notify } from "@/lib/notify";
import { plainView } from "@/lib/upload-view";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany } from "@/test/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";
import { fileOf, gate } from "@/test/uploads";

import { BUSY_WAITS_MS } from "../lib/attachment-queue";
import { chosenMedia } from "../lib/chosen-media";
import { filesToSend, keepFilesToSend } from "../lib/files-to-send";
import { ANA, JOAO, ME_ID, OBSERVATION_ID, PEDRO_ID, anAttachment, anObservation } from "../test/factories";
import { NOT_FOUND, errorJson, serveMe } from "../test/helpers";
import { OBSERVATION_FILES_TEXTS } from "./observation-files";
import { ObservationPage } from "./observation-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
const reducing = vi.hoisted(() => ({ hook: null as (() => Promise<void>) | null }));
vi.mock("@/lib/media", async (original) => ({
  ...(await original<typeof import("@/lib/media")>()),
  reducePhoto: async () => {
    await reducing.hook?.();
    return new File(["jpeg"], "foto.jpg", { type: "image/jpeg" });
  },
}));
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type AttachmentData = components["schemas"]["AttachmentData"];
type Refusal = Response | null;

const PICTURE_URL = "blob:foto";
const never = new Promise<Refusal>(() => undefined);
const refusal = (status: number, code: string, message: string) => HttpResponse.json(errorJson(code, message), { status });
const picture = () => new HttpResponse("jpeg", { headers: { "Content-Type": "image/jpeg" } });

async function sentFile(request: Request) {
  const body = Buffer.from(await request.arrayBuffer()).toString("latin1");
  const [, type, content] = /Content-Type: (\S+)\r\n\r\n([\s\S]*)\r\n--/.exec(body) ?? [];
  return { type, size: content.length, content };
}

function serve(attachments: AttachmentData[] = []) {
  const state = {
    attachments,
    sent: [] as { type: string; size: number; company: string | null }[],
    lastSent: "",
    removed: [] as string[],
    reads: 0,
    readable: true,
    answer: (() => null) as (attempt: number) => Refusal | Promise<Refusal>,
    removal: (() => null) as () => Refusal,
    preview: picture as () => Response,
  };
  server.use(
    http.get("/observations/{id}", ({ response }) => {
      state.reads += 1;
      return state.readable
        ? response(200).json({ data: anObservation({ attachments: state.attachments }) })
        : response.untyped(Response.error());
    }),
    http.post("/observations/{id}/attachments", async ({ request, response }) => {
      const { type, size, content } = await sentFile(request);
      state.sent.push({ type, size, company: request.headers.get("X-Company-Id") });
      state.lastSent = content;
      const refused = await state.answer(state.sent.length);
      if (refused) return response.untyped(refused);
      const added = anAttachment({
        id: `sent-${state.sent.length}`,
        kind: type.startsWith("video/") ? "video" : "photo",
        content_type: type,
        size_bytes: size,
      });
      state.attachments = [...state.attachments, added];
      return response(201).json({ data: added });
    }),
    http.delete("/observations/{id}/attachments/{attachment_id}", ({ params, response }) => {
      state.removed.push(params.attachment_id);
      const refused = state.removal();
      if (refused) return response.untyped(refused);
      state.attachments = state.attachments.map((each) =>
        each.id === params.attachment_id ? { ...each, removed_at: "2026-10-17T12:00:00Z", removed_by: ANA } : each,
      );
      return response(200).json({ data: state.attachments.find(({ id }) => id === params.attachment_id) as AttachmentData });
    }),
    http.get("/observations/{id}/attachments/{attachment_id}/preview", ({ response }) => response.untyped(state.preview())),
    http.get("/observations/{id}/attachments/{attachment_id}", ({ response }) => response.untyped(picture())),
  );
  return state;
}

const open = ({ userId = ME_ID, membership = restrictedTo() } = {}) =>
  renderInCompany(<ObservationPage id={OBSERVATION_ID} />, { userId, membership });

const photo = () => fileOf(20, "foto.jpg", "image/jpeg");
const video = () => fileOf(30, "MOV_1.mp4", "video/mp4");

function keep(...files: File[]) {
  keepFilesToSend(
    OBSERVATION_ID,
    chosenMedia(files, []).map((row) => ({ ...row, reduced: true, view: plainView("waiting", row.file.size) })),
  );
}

const rowOf = async (name: string) => (await screen.findByText(name)).closest("li") as HTMLElement;
const tile = (name: string) => screen.findByRole("button", { name: `Abrir ${name}` });
const count = (files: number) => screen.findByRole("heading", { level: 2, name: `Fotos e vídeos (${files})` });
const AGAIN = { name: "Tentar de novo o envio de Foto 1" };

beforeEach(() => {
  reducing.hook = null;
  (BUSY_WAITS_MS as number[]).splice(0, BUSY_WAITS_MS.length, 5, 5, 5);
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
  vi.spyOn(URL, "createObjectURL").mockReturnValue(PICTURE_URL);
  vi.spyOn(URL, "revokeObjectURL").mockReturnValue(undefined);
  vi.spyOn(notify, "success");
  vi.spyOn(notify, "error");
  resetNavigation();
  serveMe();
});

describe("ObservationFiles, sending", () => {
  it("sends what the form kept, one at a time and in the order chosen, and forgets it (AC-20)", async () => {
    const scrolled = vi.spyOn(Element.prototype, "scrollIntoView");
    const state = serve();
    const first = gate();
    state.answer = (attempt) => (attempt === 1 ? first.wait.then(() => null) : null);
    keep(photo(), video());
    open();
    await waitFor(() => expect(state.sent).toHaveLength(1));
    expect(await rowOf("Foto 1")).toHaveTextContent("Enviando… 0%");
    expect(await rowOf("Vídeo 1")).toHaveTextContent("Aguardando");
    expect(await count(0)).toBeInTheDocument();
    expect(scrolled).toHaveBeenCalledWith({ block: "start" });
    expect(filesToSend(OBSERVATION_ID)).toEqual([]);

    first.open();
    expect(await tile("vídeo 1 de 1")).toBeInTheDocument();
    expect(await tile("foto 1 de 1")).toBeInTheDocument();
    expect(await count(2)).toBeInTheDocument();
    expect(state.sent).toEqual([
      { type: "image/jpeg", size: 20, company: aCompany().id },
      { type: "video/mp4", size: 30, company: aCompany().id },
    ]);
    expect(vi.mocked(notify.success).mock.calls).toEqual([["Foto enviada."], ["Vídeo enviado."]]);
    expect(screen.queryByText("Vídeo 1")).not.toBeInTheDocument();
  });

  it("takes more files on the page itself, numbered after the ones it has", async () => {
    const scrolled = vi.spyOn(Element.prototype, "scrollIntoView");
    const state = serve([anAttachment()]);
    const converting = gate();
    reducing.hook = () => converting.wait;
    open();
    await tile("foto 1 de 1");
    expect(screen.getByText("Fotos: 1 de 10 · Vídeos: 0 de 3")).toBeInTheDocument();
    expect(scrolled).not.toHaveBeenCalledWith({ block: "start" });
    await userEvent.upload(screen.getByLabelText("Escolher arquivos"), fileOf(20, "IMG_2.png", "image/png"));
    const row = await rowOf("Foto 2");
    await waitFor(() => expect(row).toHaveTextContent("Preparando…"));
    expect(state.sent).toEqual([]);

    converting.open();
    expect(await tile("foto 2 de 2")).toBeInTheDocument();
    expect(state.sent).toEqual([{ type: "image/jpeg", size: 4, company: aCompany().id }]);
    expect(screen.getByText("Fotos: 2 de 10 · Vídeos: 0 de 3")).toBeInTheDocument();
  });

  it("sends a video without the place where it was filmed", async () => {
    const PLACE = "+12.3456-065.4321/";
    const box = (type: string, content: string) => `${String.fromCharCode(0, 0, 0, 8 + content.length)}${type}${content}`;
    const filmed = box("moov", box("udta", PLACE)) + box("mdat", "imagem e som");
    const clip = new File([filmed], "MOV_2.mp4", { type: "video/mp4" });
    const state = serve();
    open();
    await userEvent.upload(await screen.findByLabelText("Escolher arquivos"), clip);
    expect(await tile("vídeo 1 de 1")).toBeInTheDocument();
    expect(state.sent).toEqual([{ type: "video/mp4", size: filmed.length, company: aCompany().id }]);
    expect(state.lastSent).toContain("imagem e som");
    expect(state.lastSent).not.toContain(PLACE);
  });

  it.each([
    ["sends it again when the server doesn't have it", false, 2],
    ["doesn't send again the one the server has", true, 1],
  ])("after a lost answer, %s", async (_, isStored, times) => {
    const state = serve([anAttachment({ id: "older", size_bytes: 20 })]);
    state.answer = (attempt) => {
      if (attempt > 1) return null;
      if (isStored) state.attachments = [...state.attachments, anAttachment({ id: "stored", size_bytes: 20 })];
      return Response.error();
    };
    keep(photo());
    open();
    const again = await screen.findByRole("button", AGAIN);
    expect(await rowOf("Foto 1")).toHaveTextContent("Envio interrompido. Toque em Tentar de novo.");
    await userEvent.click(again);
    expect(await tile("foto 2 de 2")).toBeInTheDocument();
    expect(state.sent).toHaveLength(times);
    expect(vi.mocked(notify.success).mock.calls).toEqual([["Foto enviada."]]);
    expect(screen.queryByRole("button", AGAIN)).not.toBeInTheDocument();
  });

  it("sends nothing again while it can't read what the server has", async () => {
    const state = serve();
    state.answer = (attempt) => (attempt === 1 ? Response.error() : null);
    keep(photo());
    open();
    const again = await screen.findByRole("button", AGAIN);
    const { reads } = state;
    state.readable = false;
    await userEvent.click(again);
    await waitFor(() => expect(state.reads).toBeGreaterThan(reads));
    await screen.findByRole("button", AGAIN);
    expect(state.sent).toHaveLength(1);

    state.readable = true;
    await userEvent.click(screen.getByRole("button", AGAIN));
    expect(await tile("foto 1 de 1")).toBeInTheDocument();
    expect(state.sent).toHaveLength(2);
  });

  it("goes on by itself when the connection is back", async () => {
    const state = serve();
    state.answer = (attempt) => (attempt === 1 ? Response.error() : null);
    keep(photo());
    open();
    await screen.findByRole("button", AGAIN);
    act(() => void window.dispatchEvent(new Event("online")));
    expect(await tile("foto 1 de 1")).toBeInTheDocument();
    expect(state.sent).toHaveLength(2);
  });

  it("keeps a refused one with the server's words, sends the next, and no longer asks before leaving", async () => {
    const state = serve();
    state.answer = (attempt) =>
      attempt === 1 ? refusal(422, "attachment_limit", "Esta observação já tem 10 fotos.") : null;
    keep(photo(), video());
    open();
    expect(await tile("vídeo 1 de 1")).toBeInTheDocument();
    expect(await rowOf("Foto 1")).toHaveTextContent("Esta observação já tem 10 fotos.");
    expect(screen.queryByRole("button", AGAIN)).not.toBeInTheDocument();
    const leave = vi.fn();
    act(() => leavePage(leave));
    expect(leave).toHaveBeenCalledOnce();
    await userEvent.click(screen.getByRole("button", { name: "Remover da lista: Foto 1" }));
    expect(screen.queryByText("Foto 1")).not.toBeInTheDocument();
  });

  it.each([
    [2, 3, "Abrir foto 1 de 1"],
    [9, 4, AGAIN.name],
  ])("tries again by itself a server busy %i times, %i times at most", async (busy, times, button) => {
    const state = serve();
    state.answer = (attempt) =>
      attempt <= busy
        ? refusal(503, "busy", "Muitos arquivos sendo enviados agora. Tente novamente em instantes.")
        : null;
    keep(photo());
    open();
    expect(await screen.findByRole("button", { name: button })).toBeInTheDocument();
    expect(state.sent).toHaveLength(times);
  });

  it("stops the one being sent, reads the observation again and goes on with the next", async () => {
    const state = serve();
    state.answer = (attempt) => (attempt === 1 ? never : null);
    keep(photo(), video());
    open();
    await waitFor(() => expect(state.sent).toHaveLength(1));
    const { reads } = state;
    await userEvent.click(screen.getByRole("button", { name: "Cancelar envio de Foto 1" }));
    expect(await tile("vídeo 1 de 1")).toBeInTheDocument();
    expect(screen.queryByText("Foto 1")).not.toBeInTheDocument();
    expect(state.reads).toBeGreaterThan(reads);
    expect(vi.mocked(notify.success).mock.calls).toEqual([["Vídeo enviado."]]);
  });

  it("asks before leaving while something was not sent, and leaving drops it", async () => {
    const state = serve();
    state.answer = () => never;
    keep(photo(), video());
    open();
    await waitFor(() => expect(state.sent).toHaveLength(1));
    const leave = vi.fn();
    act(() => leavePage(leave));
    const question = within(await screen.findByRole("alertdialog", { name: "Sair sem terminar o envio?" }));
    expect(question.getByText(OBSERVATION_FILES_TEXTS.leaving)).toBeInTheDocument();
    await userEvent.click(question.getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(leave).not.toHaveBeenCalled();
    expect(screen.getByText("Foto 1")).toBeInTheDocument();

    act(() => leavePage(leave));
    await userEvent.click(await screen.findByRole("button", { name: "Sair desta tela" }));
    expect(leave).toHaveBeenCalledOnce();
    await waitFor(() => expect(screen.queryByText("Foto 1")).not.toBeInTheDocument());
    expect(state.sent).toHaveLength(1);
  });

  it("asks before going back to the round while something was not sent", async () => {
    setLocation(`/tarefas/observacoes/${OBSERVATION_ID}`, "setor=shop");
    const state = serve();
    state.answer = () => never;
    keep(photo());
    open({ membership: restrictedTo("observation:create") });
    await waitFor(() => expect(state.sent).toHaveLength(1));
    await userEvent.click(screen.getByRole("link", { name: "Voltar para a vistoria" }));
    const question = await screen.findByRole("alertdialog", { name: "Sair sem terminar o envio?" });
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(within(question).getByRole("button", { name: "Sair desta tela" }));
    expect(router.push).toHaveBeenCalledExactlyOnceWith("/tarefas/vistoria?setor=shop");
  });
});

describe("ObservationFiles, the saved ones", () => {
  it.each([
    ["its author", ME_ID, [], ["foto 1"], true],
    ["who edits observations", PEDRO_ID, ["observation:read", "observation:update"], ["foto 1", "foto 2"], true],
    ["who only reads", PEDRO_ID, ["observation:read"], [], false],
  ])("lets %s send and remove only what they may (AC-23)", async (_, userId, permissions, removable, sends) => {
    serve([anAttachment(), anAttachment({ id: "attachment-2", uploaded_by: JOAO })]);
    open({ userId, membership: restrictedTo(...permissions) });
    for (const name of ["foto 1", "foto 2"]) {
      await userEvent.click(await screen.findByRole("button", { name: `Ações da ${name}` }));
      const entries = (await screen.findAllByRole("menuitem")).map((entry) => entry.textContent);
      expect(entries).toEqual((removable as string[]).includes(name) ? ["Abrir", "Remover foto"] : ["Abrir"]);
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
    }
    expect(screen.queryAllByLabelText("Escolher arquivos")).toHaveLength(sends ? 1 : 0);
  });

  it("removes one after asking, moves the focus to the title and says who removed it (AC-23)", async () => {
    const state = serve([anAttachment({ kind: "video", content_type: "video/mp4" })]);
    open();
    expect(await screen.findByText("Ana Souza · 1,8 MB")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ações do vídeo 1" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover vídeo" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover este vídeo?" });
    expect(dialog).toHaveAccessibleDescription(OBSERVATION_FILES_TEXTS.irreversible);
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await screen.findByText("Vídeo removido por Ana Souza em 17/10/2026.")).toBeInTheDocument();
    expect(state.removed).toEqual(["attachment-1"]);
    expect(notify.success).toHaveBeenCalledWith("Vídeo removido.");
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Fotos e vídeos (0)" })).toHaveFocus());
  });

  it.each([
    ["counts as removed one that somebody removed first", 404, true],
    ["keeps the question open when the removal fails", 500, false],
  ])("%s", async (_, status, isDone) => {
    const state = serve([anAttachment()]);
    state.removal = () =>
      status === 404 ? HttpResponse.json(NOT_FOUND, { status }) : refusal(status, "internal", "Erro interno. Tente novamente.");
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Ações da foto 1" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover foto" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover esta foto?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    if (isDone) {
      await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Foto removida."));
      await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
      expect(notify.error).not.toHaveBeenCalled();
    } else {
      await waitFor(() => expect(notify.error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
      expect(screen.getByRole("alertdialog", { name: "Remover esta foto?" })).toBeInTheDocument();
      expect(notify.success).not.toHaveBeenCalled();
    }
  });

  it("says when a photo doesn't load in its place, and reads it again", async () => {
    const state = serve([anAttachment()]);
    state.preview = () => refusal(502, "internal", "Não foi possível ler o arquivo.");
    const { container } = open();
    const again = await screen.findByRole("button", { name: "Tentar de novo: foto 1" });
    expect(screen.getByText("Não foi possível carregar")).toBeInTheDocument();
    state.preview = picture;
    await userEvent.click(again);
    await waitFor(() => expect(container.querySelectorAll(`img[src="${PICTURE_URL}"]`)).toHaveLength(1));
    expect(screen.queryByText("Não foi possível carregar")).not.toBeInTheDocument();
  });

  it("opens each one by its number, with who sent it and where it was", async () => {
    serve([anAttachment({ id: "attachment-0", kind: "video", content_type: "video/mp4" }), anAttachment()]);
    open();
    await userEvent.click(await tile("foto 1 de 1"));
    const seen = within(await screen.findByRole("dialog", { name: "Foto 1 de 1" }));
    expect(seen.getByText("Ana Souza · 17/10/2026 às 08:33")).toBeInTheDocument();
    const alt = "Foto 1 de 1 da observação de 17/10/2026, Moega, telhado";
    expect(await seen.findByRole("img", { name: alt })).toHaveAttribute("src", PICTURE_URL);
    await userEvent.click(seen.getByRole("button", { name: "Vídeo anterior" }));
    const played = within(await screen.findByRole("dialog", { name: "Vídeo 1 de 1" }));
    expect(played.getByRole("button", { name: "Tocar vídeo (1,8 MB)" })).toBeInTheDocument();
  });

  it("is accessible with files saved, removed, failed and still to send", async () => {
    const state = serve([
      anAttachment(),
      anAttachment({ id: "attachment-2", kind: "video", content_type: "video/mp4" }),
      anAttachment({ id: "attachment-3", removed_at: "2026-10-18T12:00:00Z", removed_by: ANA }),
    ]);
    state.answer = () => Response.error();
    state.preview = () => refusal(502, "internal", "Não foi possível ler o arquivo.");
    keep(photo());
    const { container } = open();
    await screen.findByRole("button", AGAIN);
    await screen.findByRole("button", { name: "Tentar de novo: foto 1" });
    expect(screen.getByText("Foto removida por Ana Souza em 18/10/2026.")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
