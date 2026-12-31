import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { leavePage } from "@/lib/leaving";
import { notify } from "@/lib/notify";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { plainView } from "@/lib/upload-view";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany } from "@/test/factories";
import { parseMultipart } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { PART_SIZE, aLiveUpload, digestOf, serveUploads } from "@/test/msw/uploads";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";
import { fileOf, gate, shortenPartRetries } from "@/test/uploads";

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
const room = vi.hoisted(() => ({ bytes: 0 }));
vi.mock("@/lib/upload-view", async (original) => ({
  ...(await original<typeof import("@/lib/upload-view")>()),
  TOO_MANY_OPENS_WAIT_MS: 1_000,
  hasRoom: (open: readonly number[], size: number) => open.reduce((sum, each) => sum + each, size) <= room.bytes,
}));
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type AttachmentData = components["schemas"]["AttachmentData"];
type Refusal = Response | null;

const PICTURE_URL = "blob:foto";
const KEPT_UNTIL = "27/11 às 14:30";
const FULL = "Você já tem 100 MB de arquivos sendo enviados. Termine ou cancele um envio e tente de novo.";
const TARGET = { purpose: "tasks_observation_attachment", target: { observation_id: OBSERVATION_ID } };
const never = new Promise<Refusal>(() => undefined);
const refusal = (status: number, code: string, message: string) => HttpResponse.json(errorJson(code, message), { status });
const picture = () => new HttpResponse("jpeg", { headers: { "Content-Type": "image/jpeg" } });
const bytesOf = async (file: File) => Buffer.from(await file.arrayBuffer());

function serve(attachments: AttachmentData[] = []) {
  const uploads = serveUploads();
  const digests = new Map<string, string>();
  const state = {
    uploads,
    attachments,
    sent: [] as { name: string | null; size: number; company: string | null }[],
    removed: [] as string[],
    reads: 0,
    readable: true,
    answer: (() => null) as (attempt: number, store: () => AttachmentData) => Refusal | Promise<Refusal>,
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
      const body = Buffer.from(await request.arrayBuffer()).toString();
      const form = parseMultipart(body, request.headers.get("Content-Type") ?? "");
      const session = uploads.sessions.get(form.get("upload_id") ?? "");
      if (!session || form.has("file")) throw new Error("the file must come in parts");
      const name = form.get("file_name");
      state.sent.push({ name, size: session.size_bytes, company: request.headers.get("X-Company-Id") });
      const store = () => {
        const isVideo = name === "video.mp4";
        const added = anAttachment({
          id: `sent-${state.sent.length}`,
          kind: isVideo ? "video" : "photo",
          content_type: isVideo ? "video/mp4" : "image/jpeg",
          size_bytes: session.size_bytes,
        });
        session.state = "settled";
        digests.set(added.id, session.sha256);
        state.attachments = [...state.attachments, added];
        return added;
      };
      const refused = await state.answer(state.sent.length, store);
      if (refused) return response.untyped(refused);
      const twin = state.attachments.find(({ id }) => digests.get(id) === session.sha256);
      return twin ? response(200).json({ data: twin }) : response(201).json({ data: store() });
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

const photo = (seed = 1) => fileOf(20, "foto.jpg", "image/jpeg", seed);
const video = (size = 30, seed = 1) => fileOf(size, "MOV_1.mp4", "video/mp4", seed);

function keep(...files: File[]) {
  keepFilesToSend(
    OBSERVATION_ID,
    chosenMedia(files, []).map((row) => ({ ...row, reduced: true, view: plainView("waiting", row.file.size) })),
  );
}

const rowOf = async (name: string) => (await screen.findByText(name)).closest("li") as HTMLElement;
const tile = (name: string) => screen.findByRole("button", { name: `Abrir ${name}` });
const count = (files: number) => screen.findByRole("heading", { level: 2, name: `Fotos e vídeos (${files})` });
const button = (name: string) => screen.findByRole("button", { name });
const told = (message: string) =>
  waitFor(() => expect(vi.mocked(notify.success).mock.calls).toEqual([[message]]));
const AGAIN = "Tentar de novo o envio de Foto 1";
const VIDEO_AGAIN = "Tentar de novo o envio de Vídeo 1";

beforeEach(() => {
  reducing.hook = null;
  room.bytes = 100 * PART_SIZE;
  shortenPartRetries();
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
  vi.spyOn(URL, "createObjectURL").mockReturnValue(PICTURE_URL);
  vi.spyOn(URL, "revokeObjectURL").mockReturnValue(undefined);
  vi.spyOn(notify, "success");
  vi.spyOn(notify, "info");
  vi.spyOn(notify, "error");
  resetNavigation();
  serveMe();
});

describe("ObservationFiles, sending", () => {
  it("sends what the form kept in parts, one file at a time and in the order chosen, and forgets it (AC-20, AC-21)", async () => {
    const scrolled = vi.spyOn(Element.prototype, "scrollIntoView");
    const state = serve();
    const first = gate();
    state.answer = (attempt) => (attempt === 1 ? first.wait.then(() => null) : null);
    keep(photo(), video());
    open();
    await waitFor(() => expect(state.sent).toHaveLength(1));
    expect(await rowOf("Foto 1")).toHaveTextContent("Anexando…");
    expect(await rowOf("Vídeo 1")).toHaveTextContent("Aguardando");
    expect(state.uploads.opens).toHaveLength(1);
    expect(await count(0)).toBeInTheDocument();
    expect(scrolled).toHaveBeenCalledWith({ block: "start" });
    expect(filesToSend(OBSERVATION_ID)).toEqual([]);

    first.open();
    expect(await tile("vídeo 1 de 1")).toBeInTheDocument();
    expect(await tile("foto 1 de 1")).toBeInTheDocument();
    expect(await count(2)).toBeInTheDocument();
    expect(state.uploads.opens).toEqual([
      { company: aCompany().id, input: { ...TARGET, size_bytes: 20, sha256: digestOf(await bytesOf(photo())) } },
      { company: aCompany().id, input: { ...TARGET, size_bytes: 30, sha256: digestOf(await bytesOf(video())) } },
    ]);
    expect(state.sent).toEqual([
      { name: "foto.jpg", size: 20, company: aCompany().id },
      { name: "video.mp4", size: 30, company: aCompany().id },
    ]);
    await told("2 arquivos enviados.");
    expect(screen.queryByText("Vídeo 1")).not.toBeInTheDocument();
  });

  it("says once, at the end, how many were sent, even when the last one stops", async () => {
    const state = serve();
    state.uploads.failPart = ({ id }) => (id.endsWith("3") ? "network" : null);
    keep(photo(), photo(2), video());
    open();
    await button(VIDEO_AGAIN);
    expect(await count(2)).toBeInTheDocument();
    await told("2 arquivos enviados.");
  });

  it("takes more files on the page itself, numbered after the ones it has, and sends the reduced photo", async () => {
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
    expect(state.uploads.opens).toEqual([]);

    converting.open();
    expect(await tile("foto 2 de 2")).toBeInTheDocument();
    expect(state.uploads.opens[0].input).toMatchObject({ size_bytes: 4, sha256: digestOf(Buffer.from("jpeg")) });
    expect(state.sent).toEqual([{ name: "foto.jpg", size: 4, company: aCompany().id }]);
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
    const [id] = state.uploads.sessions.keys();
    const stored = state.uploads.bytesOf(id);
    expect(state.sent).toEqual([{ name: "video.mp4", size: filmed.length, company: aCompany().id }]);
    expect(state.uploads.opens[0].input.sha256).toBe(digestOf(stored));
    expect(stored.toString("latin1")).toContain("imagem e som");
    expect(stored.toString("latin1")).not.toContain(PLACE);
  });

  it("puts a video together when its parts arrive out of order", async () => {
    const state = serve();
    const third = gate();
    state.uploads.onPart = ({ n }) => {
      if (n === 3) window.setTimeout(third.open, 20);
      return n === 2 ? third.wait : undefined;
    };
    const clip = video(3 * PART_SIZE);
    keep(clip);
    open();
    expect(await tile("vídeo 1 de 1")).toBeInTheDocument();
    const [[id, session]] = state.uploads.sessions;
    expect([...session.parts.keys()]).toEqual([1, 3, 2]);
    expect(state.uploads.bytesOf(id).equals(await bytesOf(clip))).toBe(true);
    expect(state.sent).toHaveLength(1);
  });

  it("says where the signal was cut and until when it is kept, and sends only the missing part (AC-22)", async () => {
    const state = serve();
    let isCut = true;
    state.uploads.failPart = ({ n }) => (isCut && n === 2 ? "network" : null);
    keep(video(2 * PART_SIZE));
    open();
    const again = await button(VIDEO_AGAIN);
    const row = await rowOf("Vídeo 1");
    expect(row).toHaveTextContent("Envio interrompido em 50%.");
    expect(row).toHaveTextContent(UPLOAD_TEXTS.interruptedBody(KEPT_UNTIL));
    isCut = false;
    const before = state.uploads.partCalls.length;
    await userEvent.click(again);
    expect(await tile("vídeo 1 de 1")).toBeInTheDocument();
    expect(state.uploads.partCalls.slice(before).map(({ n }) => n)).toEqual([2]);
    expect(state.uploads.sessions.size).toBe(1);
    expect(state.sent).toHaveLength(1);
  });

  it("goes on by itself when the connection is back, but not under the question to cancel", async () => {
    const state = serve();
    const second = gate();
    let isCut = true;
    state.uploads.onPart = ({ n }) => (n === 3 ? second.wait : undefined);
    state.uploads.failPart = ({ n }) => {
      if (n === 2) second.open();
      return isCut && n === 3 ? "network" : null;
    };
    keep(video(3 * PART_SIZE));
    open();
    await button(VIDEO_AGAIN);
    isCut = false;
    await userEvent.click(await button("Cancelar envio de Vídeo 1"));
    const question = within(await screen.findByRole("alertdialog", { name: "Cancelar o envio?" }));
    act(() => void window.dispatchEvent(new Event("online")));
    expect(await rowOf("Vídeo 1")).toHaveTextContent("Envio interrompido em 66%.");
    await userEvent.click(question.getByRole("button", { name: "Voltar" }));
    expect(await tile("vídeo 1 de 1")).toBeInTheDocument();
    expect(state.uploads.canceled).toEqual([]);
  });

  it("says that the observation already had the same photo, without repeating it", async () => {
    const state = serve();
    keep(photo(), photo());
    open();
    await waitFor(() => expect(notify.info).toHaveBeenCalledWith("Esta foto já estava na observação."));
    expect(await tile("foto 1 de 1")).toBeInTheDocument();
    expect(await count(1)).toBeInTheDocument();
    expect(state.sent).toHaveLength(2);
    expect(screen.queryByText("Foto 2")).not.toBeInTheDocument();
    await told("Foto enviada.");
  });

  it.each<[string, () => Response]>([
    ["was lost", () => Response.error()],
    ["says that the upload expired", () => refusal(410, "upload_expired", "O envio expirou. Selecione o arquivo de novo.")],
  ])("finds by itself a file that was saved when the answer %s", async (_, answer) => {
    const state = serve([anAttachment({ id: "older", size_bytes: 20 })]);
    state.answer = (attempt, store) => {
      store();
      return answer();
    };
    keep(photo());
    open();
    expect(await tile("foto 2 de 2")).toBeInTheDocument();
    expect(state.sent).toHaveLength(1);
    await told("Foto enviada.");
    expect(screen.queryByText("Foto 1")).not.toBeInTheDocument();
  });

  it("attaches again after a lost answer, without sending the parts again, when the file isn't there", async () => {
    const state = serve([anAttachment({ id: "older", size_bytes: 20 })]);
    state.answer = (attempt) => (attempt === 1 ? Response.error() : null);
    keep(photo());
    open();
    const again = await button(AGAIN);
    expect(await rowOf("Foto 1")).toHaveTextContent("Envio interrompido em 100%.");
    await userEvent.click(again);
    expect(await tile("foto 2 de 2")).toBeInTheDocument();
    expect(state.sent).toHaveLength(2);
    expect(state.uploads.partCalls).toHaveLength(1);
    expect(state.uploads.sessions.size).toBe(1);
  });

  it("sends nothing again while it can't read what the server has", async () => {
    const state = serve();
    state.answer = (attempt) => {
      if (attempt > 1) return null;
      state.readable = false;
      return Response.error();
    };
    keep(photo());
    open();
    const again = await button(AGAIN);
    const { reads } = state;
    await userEvent.click(again);
    await waitFor(() => expect(state.reads).toBeGreaterThan(reads));
    await button(AGAIN);
    expect(state.uploads.opens).toHaveLength(1);

    state.readable = true;
    await userEvent.click(await button(AGAIN));
    expect(await tile("foto 1 de 1")).toBeInTheDocument();
    expect(state.sent).toHaveLength(2);
  });

  it.each([
    [410, "upload_expired", "O envio expirou. Envie o arquivo de novo."],
    [422, "upload_corrupt", "Não foi possível conferir o arquivo. Envie de novo."],
  ])("asks for the file again from zero after a %i %s", async (status, code, text) => {
    const state = serve();
    state.answer = (attempt) => {
      if (attempt > 1) return null;
      for (const session of state.uploads.sessions.values()) session.state = "expired";
      return refusal(status, code, "Selecione o arquivo de novo.");
    };
    keep(photo());
    open();
    const again = await button("Enviar Foto 1 de novo");
    expect(await rowOf("Foto 1")).toHaveTextContent(`Não enviado. ${text}`);
    await userEvent.click(again);
    expect(await tile("foto 1 de 1")).toBeInTheDocument();
    expect(state.uploads.sessions.size).toBe(2);
  });

  it.each([
    ["to open", 0],
    ["to attach", 1],
  ])("keeps one refused %s with the server's words, frees its room before the next, and asks nothing on leaving", async (moment, canceled) => {
    const message = "Esta observação já tem 10 fotos.";
    const state = serve();
    const canceledBefore: number[] = [];
    if (moment === "to open") state.uploads.failOpen = [{ status: 422, code: "attachment_limit", message }];
    else state.answer = (attempt) => (attempt === 1 ? refusal(422, "attachment_limit", message) : null);
    state.uploads.onOpen = () => {
      canceledBefore.push(state.uploads.canceled.length);
      return null;
    };
    keep(photo(), video());
    open();
    expect(await tile("vídeo 1 de 1")).toBeInTheDocument();
    expect(await rowOf("Foto 1")).toHaveTextContent(message);
    expect(screen.queryByRole("button", { name: AGAIN })).not.toBeInTheDocument();
    expect(canceledBefore.at(-1)).toBe(canceled);
    const leave = vi.fn();
    act(() => leavePage(leave));
    expect(leave).toHaveBeenCalledOnce();
    await userEvent.click(await button("Remover da lista: Foto 1"));
    expect(screen.queryByText("Foto 1")).not.toBeInTheDocument();
    expect(state.uploads.canceled).toHaveLength(canceled);
  });

  it("waits and goes on by itself after too many files in a short time, losing none", async () => {
    const state = serve();
    const message = "Muitas tentativas. Tente novamente mais tarde.";
    state.uploads.failOpen = [{ status: 429, code: "too_many_requests", message }];
    const letScreenLock = vi.fn(() => Promise.resolve());
    const request = vi.fn(() => Promise.resolve({ release: letScreenLock }));
    Object.defineProperty(navigator, "wakeLock", { configurable: true, value: { request } });
    keep(photo(), video());
    open();
    expect(await within(await rowOf("Foto 1")).findByText(UPLOAD_TEXTS.tooManyOpens)).toBeInTheDocument();
    expect(await rowOf("Vídeo 1")).toHaveTextContent("Aguardando");
    expect(state.uploads.opens).toHaveLength(1);
    expect(request).toHaveBeenCalledOnce();
    expect(letScreenLock).not.toHaveBeenCalled();
    expect(await tile("foto 1 de 1")).toBeInTheDocument();
    expect(await tile("vídeo 1 de 1")).toBeInTheDocument();
    expect(state.uploads.opens).toHaveLength(3);
    expect(notify.error).not.toHaveBeenCalled();
    await waitFor(() => expect(letScreenLock).toHaveBeenCalled());
    Reflect.deleteProperty(navigator, "wakeLock");
  });

  it("offers to cancel the uploads that stopped when they hold the 100 MB, and then goes on by itself", async () => {
    const state = serve();
    state.uploads.left = [aLiveUpload(), aLiveUpload({ id: "left-2", size_bytes: 40 * PART_SIZE })];
    state.uploads.onOpen = () =>
      state.uploads.left.length > 0 ? { status: 429, code: "upload_budget", message: FULL } : null;
    keep(photo());
    const { container } = open();
    expect(await screen.findByText("2 envios que não terminaram ocupam 100,0 MB dos seus 100 MB.")).toBeInTheDocument();
    expect(await rowOf("Foto 1")).toHaveTextContent(`Não enviado. ${FULL}`);
    expect(await seriousAxeViolations(container)).toEqual([]);
    const offer = await button("Cancelar os envios parados");
    await userEvent.click(offer);
    const ask = () => screen.findByRole("alertdialog", { name: "Cancelar os envios parados?" });
    await userEvent.click(within(await ask()).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(offer).toHaveFocus());
    expect(state.uploads.canceled).toEqual([]);

    await userEvent.click(offer);
    await userEvent.click(within(await ask()).getByRole("button", { name: "Cancelar os envios" }));
    expect(await tile("foto 1 de 1")).toBeInTheDocument();
    expect(state.uploads.canceled).toEqual(["left-1", "left-2"]);
    expect(screen.queryByRole("button", { name: "Cancelar os envios parados" })).not.toBeInTheDocument();
    const heading = await count(1);
    await waitFor(() => expect(heading).toHaveFocus());
  });

  it("cancels the one being sent on the server before the next starts", async () => {
    const state = serve();
    const first = gate();
    const canceledBefore: number[] = [];
    state.uploads.onPart = ({ id }) => (id.endsWith("1") ? first.wait : undefined);
    state.uploads.onOpen = () => {
      canceledBefore.push(state.uploads.canceled.length);
      return null;
    };
    keep(photo(), video());
    open();
    await waitFor(() => expect(state.uploads.partCalls).toHaveLength(1));
    await userEvent.click(await button("Cancelar envio de Foto 1"));
    expect(await tile("vídeo 1 de 1")).toBeInTheDocument();
    expect(screen.queryByText("Foto 1")).not.toBeInTheDocument();
    expect(canceledBefore).toEqual([0, 1]);
    expect(state.uploads.canceled).toEqual([state.uploads.partCalls[0].id]);
    await told("Vídeo enviado.");
    first.open();
  });

  it("waits while an interrupted video holds the room, and goes on once that one is canceled", async () => {
    room.bytes = 3 * PART_SIZE;
    const state = serve();
    state.uploads.failPart = ({ id, n }) => (id.endsWith("1") && n === 2 ? "network" : null);
    keep(video(2 * PART_SIZE), video(2 * PART_SIZE, 2));
    open();
    await button(VIDEO_AGAIN);
    expect(await rowOf("Vídeo 2")).toHaveTextContent("Aguardando os envios anteriores terminarem");
    expect(state.uploads.opens).toHaveLength(1);
    await userEvent.click(await button("Cancelar envio de Vídeo 1"));
    expect(await tile("vídeo 1 de 1")).toBeInTheDocument();
    expect(state.uploads.canceled).toHaveLength(1);
    expect(state.uploads.opens).toHaveLength(2);
  });

  it("never leaves two videos waiting for each other when one starts from zero and the other was cut", async () => {
    room.bytes = 3 * PART_SIZE;
    const state = serve();
    const message = "O envio expirou. Selecione o arquivo de novo.";
    let isCut = true;
    state.uploads.failPart = ({ id, n }) => {
      if (!isCut || n !== 2) return null;
      return id.endsWith("1") ? { status: 410, code: "upload_expired", message } : "network";
    };
    keep(video(2 * PART_SIZE), video(2 * PART_SIZE, 2));
    open();
    const again = await button("Tentar de novo o envio de Vídeo 2");
    isCut = false;
    await userEvent.click(await button("Enviar Vídeo 1 de novo"));
    expect(await rowOf("Vídeo 1")).toHaveTextContent("Aguardando os envios anteriores terminarem");
    await userEvent.click(again);
    expect(await count(2)).toBeInTheDocument();
    await told("2 arquivos enviados.");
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
    await userEvent.click(await button("Sair desta tela"));
    expect(leave).toHaveBeenCalledOnce();
    await waitFor(() => expect(screen.queryByText("Foto 1")).not.toBeInTheDocument());
    expect(state.sent).toHaveLength(1);
  });

  it("says on leaving which video goes on later and which files are lost, and cancels nothing", async () => {
    const state = serve();
    state.uploads.failPart = ({ n }) => (n === 2 ? "network" : null);
    state.answer = () => never;
    keep(video(2 * PART_SIZE), photo());
    open();
    await waitFor(() => expect(state.sent).toHaveLength(1));
    const leave = vi.fn();
    act(() => leavePage(leave));
    const question = await screen.findByRole("alertdialog", { name: "Sair sem terminar o envio?" });
    expect(question).toHaveAccessibleDescription(
      `${UPLOAD_TEXTS.leaveBody("Vídeo 1", KEPT_UNTIL)} ${OBSERVATION_FILES_TEXTS.leavingOthers}`,
    );
    await userEvent.click(within(question).getByRole("button", { name: "Sair desta tela" }));
    expect(leave).toHaveBeenCalledOnce();
    await waitFor(() => expect(screen.queryByText("Vídeo 1")).not.toBeInTheDocument());
    expect(state.uploads.canceled).toEqual([]);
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
    const seen = within(await screen.findByRole("dialog", { name: "2 de 2 · Foto" }));
    expect(seen.getByText("Ana Souza · 17/10/2026 às 08:33")).toBeInTheDocument();
    const alt = "Foto 1 de 1 da observação de 17/10/2026, Moega, telhado";
    expect(await seen.findByRole("img", { name: alt })).toHaveAttribute("src", PICTURE_URL);
    await userEvent.click(seen.getByRole("button", { name: "Vídeo anterior" }));
    const played = within(await screen.findByRole("dialog", { name: "1 de 2 · Vídeo" }));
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
    await button(AGAIN);
    await screen.findByRole("button", { name: "Tentar de novo: foto 1" });
    expect(screen.getByText("Foto removida por Ana Souza em 18/10/2026.")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
