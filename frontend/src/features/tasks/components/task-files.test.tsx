import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { Activity, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useEndSession } from "@/lib/account/end-session";
import { setActiveCompanyId } from "@/lib/active-company";
import { leavePage } from "@/lib/leaving";
import { notify } from "@/lib/notify";
import { openSessionGate } from "@/lib/session-gate";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { PART_SIZE, serveUploads } from "@/test/msw/uploads";
import { restrictedTo } from "@/test/render";
import { fileOf, gate, shortenPartRetries } from "@/test/uploads";

import type { TaskFile } from "../api/files";
import type { Task } from "../api/tasks";
import { TASK_ID, aFile, aTask } from "../test/factories";
import { errorJson, serveMe, wire } from "../test/helpers";
import { renderPage, serveTask } from "../test/render-page";
import { TaskPage } from "./task-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
const reducing = vi.hoisted(() => ({ hook: null as ((file: File) => Promise<void>) | null }));
vi.mock("@/lib/media", async (original) => ({
  ...(await original<typeof import("@/lib/media")>()),
  reducePhoto: async (file: File) => {
    await reducing.hook?.(file);
    return new File(["jpeg"], "foto.jpg", { type: "image/jpeg" });
  },
}));
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const failed = () => HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 });

function serveFiles(initial: TaskFile[]) {
  const state = {
    files: initial,
    sent: [] as unknown[],
    companies: [] as (string | null)[],
    removed: [] as string[],
    hold: null as Promise<void> | null,
    status: 201 as 200 | 201,
    refuse: null as (() => Response | null) | null,
  };
  server.use(
    http.get("/tasks/{id}/files", ({ response }) => {
      const refused = state.refuse?.();
      return refused ? response.untyped(refused) : response(200).json(wire({ data: state.files }));
    }),
    http.post("/tasks/{id}/files", async ({ request, response }) => {
      const body = await request.json();
      state.sent.push(body);
      state.companies.push(request.headers.get("X-Company-Id"));
      const { hold } = state;
      state.hold = null;
      if (hold) await hold;
      const refused = state.refuse?.();
      if (refused) return response.untyped(refused);
      const added = aFile({ id: `n${state.sent.length}`, name: body.file_name ?? null });
      state.files = [...state.files, added];
      return response(state.status).json(wire({ data: added }));
    }),
    http.delete("/tasks/{id}/files/{file_id}", ({ params, response }) => {
      state.removed.push(params.file_id);
      state.files = state.files.filter((file) => file.id !== params.file_id);
      return response(204).empty();
    }),
    http.get("/tasks/{id}/files/{file_id}/preview", ({ response }) =>
      response.untyped(new HttpResponse("jpeg", { headers: { "Content-Type": "image/jpeg" } })),
    ),
  );
  return state;
}

function Kept() {
  const [visible, setVisible] = useState(true);
  const endSession = useEndSession();
  return (
    <>
      <button type="button" onClick={() => setVisible((shown) => !shown)}>
        {visible ? "Outra tela" : "Voltar"}
      </button>
      <button type="button" onClick={() => endSession()}>
        Sair
      </button>
      <Activity mode={visible ? "visible" : "hidden"}>
        <TaskPage id={TASK_ID} />
      </Activity>
    </>
  );
}

const COMPANY = "0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10";
const OTHER = "0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a11";
const never = new Promise<void>(() => undefined);
const pauseABit = () => act(() => new Promise((resolve) => setTimeout(resolve, 60)));

async function open(files: TaskFile[], task: Partial<Task> = { caller_is_responsible: true }, permissions: string[] = []) {
  serveMe();
  serveTask(aTask(task));
  const state = serveFiles(files);
  const uploads = serveUploads();
  const view = renderPage(<Kept />, restrictedTo(...permissions));
  const section = await screen.findByRole("region", { name: "Arquivos" });
  return { state, uploads, section: within(section), ...view };
}

const chooser = () => screen.findByLabelText<HTMLInputElement>("Adicionar arquivo");

describe("TaskFiles", () => {
  afterEach(() => openSessionGate());
  beforeEach(() => {
    reducing.hook = null;
    shortenPartRetries();
    setActiveCompanyId(COMPANY);
    vi.spyOn(notify, "info");
    vi.spyOn(notify, "success");
    vi.spyOn(notify, "error");
  });

  it("lists each file with who sent it, and is accessible", async () => {
    const { section, container } = await open([
      aFile(),
      aFile({ id: "f2", kind: "excel", name: "custos.xlsx", removable: false }),
    ]);
    const [pdf, sheet] = await section.findAllByRole("listitem");
    expect(pdf).toHaveTextContent(/orcamento\.pdfPDF · 1,2 MB · João Silva/);
    expect(within(pdf).getByRole("button", { name: "Ver orcamento.pdf" })).toBeInTheDocument();
    expect(within(sheet).getByRole("button", { name: "Baixar custos.xlsx" })).toBeInTheDocument();
    expect(within(sheet).queryByRole("button", { name: /^Ações/ })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("sends the chosen files in parts, one after the other, and shows them (AC-16)", async () => {
    const { section, state, uploads } = await open([]);
    expect(await section.findByText("Nenhum arquivo ainda. Envie PDF, foto, Word ou Excel.")).toBeInTheDocument();
    await userEvent.upload(await chooser(), [
      fileOf(500, "orcamento.pdf"),
      fileOf(300, "praia.png", "image/png"),
    ]);

    expect(await section.findByRole("button", { name: "Ver praia.jpg" })).toBeInTheDocument();
    expect(uploads.opens.map(({ input }) => [input.purpose, input.target])).toEqual([
      ["tasks_task_file", { task_id: TASK_ID }],
      ["tasks_task_file", { task_id: TASK_ID }],
    ]);
    expect(state.sent).toEqual([
      { upload_id: expect.any(String), file_name: "orcamento.pdf" },
      { upload_id: expect.any(String), file_name: "praia.jpg" },
    ]);
    expect(notify.success).toHaveBeenCalledWith("Arquivo adicionado.");
    expect(notify.success).toHaveBeenCalledWith("Foto adicionada.");
  });

  it("takes iPhone photos, and a damaged one among them doesn't stop the others (#119)", async () => {
    const { section, state } = await open([]);
    reducing.hook = async (file) => {
      if (file.name === "IMG_2.HEIC") throw new Error("damaged");
    };
    await userEvent.upload(await chooser(), [
      fileOf(300, "IMG_1.HEIC", "image/heic"),
      fileOf(300, "IMG_2.HEIC", "image/heic"),
      fileOf(300, "IMG_3.HEIC", "image/heic"),
    ]);

    expect(await section.findByRole("button", { name: "Ver IMG_3.jpg" })).toBeInTheDocument();
    expect(state.sent).toEqual([
      { upload_id: expect.any(String), file_name: "IMG_1.jpg" },
      { upload_id: expect.any(String), file_name: "IMG_3.jpg" },
    ]);
    expect(section.getAllByText("Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP.")).not.toHaveLength(0);
    expect(section.getByRole("button", { name: "Remover da lista: IMG_2.HEIC" })).toBeInTheDocument();
  });

  it("sends nothing of a photo canceled while it is converted, and goes on with the next (#119)", async () => {
    const { section, state } = await open([]);
    const converting = gate();
    reducing.hook = async (file) => {
      if (file.name === "IMG_1.HEIC") await converting.wait;
    };
    await userEvent.upload(await chooser(), [
      fileOf(300, "IMG_1.HEIC", "image/heic"),
      fileOf(300, "IMG_2.HEIC", "image/heic"),
    ]);
    await userEvent.click(await section.findByRole("button", { name: "Cancelar envio de IMG_1.HEIC" }));
    converting.open();

    expect(await section.findByRole("button", { name: "Ver IMG_2.jpg" })).toBeInTheDocument();
    expect(state.sent).toEqual([{ upload_id: expect.any(String), file_name: "IMG_2.jpg" }]);
    expect(section.queryByText("IMG_1.HEIC")).not.toBeInTheDocument();
  });

  it("refuses another type and a file too large before sending", async () => {
    const { section, uploads } = await open([]);
    const large = fileOf(1, "grande.pdf");
    Object.defineProperty(large, "size", { value: 21 * 1024 * 1024 });
    await userEvent.upload(await chooser(), [fileOf(5, "antigo.doc", "application/msword"), large], { applyAccept: false });

    expect(await section.findAllByText("Envie PDF, foto (JPG, PNG ou WEBP), Word (DOCX) ou Excel (XLSX).")).not.toHaveLength(0);
    expect(await section.findAllByText("O arquivo passa de 20 MB.")).not.toHaveLength(0);
    expect(uploads.opens).toHaveLength(0);
    await userEvent.click(section.getByRole("button", { name: "Remover da lista: antigo.doc" }));
    expect(section.queryByText("antigo.doc")).not.toBeInTheDocument();
  });

  it("keeps a file the server refused, with its message", async () => {
    const { section, state } = await open([]);
    await section.findByText(/Nenhum arquivo ainda/);
    state.refuse = () =>
      state.sent.length > 0
        ? HttpResponse.json(errorJson("task_file_limit", "Esta tarefa já tem 20 arquivos."), { status: 422 })
        : null;
    await userEvent.upload(await chooser(), fileOf(500, "orcamento.pdf"));
    expect(await section.findAllByText("Não enviado. Esta tarefa já tem 20 arquivos.")).not.toHaveLength(0);
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("sends again from where it stopped after a lost answer", async () => {
    const { section, state } = await open([]);
    await section.findByText(/Nenhum arquivo ainda/);
    state.refuse = () => (state.sent.length === 1 ? failed() : null);
    await userEvent.upload(await chooser(), fileOf(500, "orcamento.pdf"));
    await userEvent.click(await section.findByRole("button", { name: "Tentar de novo o envio de orcamento.pdf" }));
    expect(await section.findByRole("button", { name: "Ver orcamento.pdf" })).toBeInTheDocument();
    expect(state.sent).toHaveLength(2);
  });

  it("removes a file after asking, and moves the focus to the title", async () => {
    const { section, state } = await open([aFile()]);
    await userEvent.click(await section.findByRole("button", { name: "Ações do arquivo orcamento.pdf" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o arquivo “orcamento.pdf”?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await section.findByText(/Nenhum arquivo ainda/)).toBeInTheDocument();
    expect(state.removed).toEqual(["f1"]);
    await waitFor(() => expect(section.getByRole("heading", { name: "Arquivos" })).toHaveFocus());
  });

  it("offers no more at 20, and only what fits below it", async () => {
    const many = (count: number) => Array.from({ length: count }, (_, index) => aFile({ id: `f${index}`, name: `${index}.pdf` }));
    const { section, uploads } = await open(many(19));
    await section.findByText("18.pdf");
    await userEvent.upload(await chooser(), [fileOf(5, "a.pdf"), fileOf(6, "b.pdf", "application/pdf", 2)]);
    expect(await section.findByRole("button", { name: "Ver a.pdf" })).toBeInTheDocument();
    expect(uploads.opens).toHaveLength(1);
    expect(section.getAllByText("Esta tarefa já tem 20 arquivos.").length).toBeGreaterThan(0);
    expect(await chooser()).toBeDisabled();
    expect(within(screen.getByRole("group", { name: "Ações da tarefa" })).getByRole("button", { name: "Tirar foto" })).toBeDisabled();
  });

  it("says that the file was already in the task", async () => {
    const { section, state } = await open([]);
    await section.findByText(/Nenhum arquivo ainda/);
    state.status = 200;
    await userEvent.upload(await chooser(), fileOf(300, "praia.png", "image/png"));
    await waitFor(() => expect(notify.info).toHaveBeenCalledWith("Este arquivo já estava na tarefa."));
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("reads the list after a lost answer, and a file saved as the 20th isn't offered again", async () => {
    const saved = Array.from({ length: 19 }, (_, index) => aFile({ id: `f${index}`, name: `${index}.pdf` }));
    const { section, state } = await open(saved);
    await section.findByText("18.pdf");
    server.use(
      http.post("/tasks/{id}/files", ({ response }) => {
        state.files = [...saved, aFile({ id: "n1", name: "orcamento.pdf", size_bytes: 500 })];
        return response.untyped(failed());
      }),
    );
    await userEvent.upload(await chooser(), fileOf(500, "orcamento.pdf"));
    expect(await section.findByRole("button", { name: "Ver orcamento.pdf" })).toBeInTheDocument();
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Arquivo adicionado."));
    expect(section.queryByRole("button", { name: /^Tentar de novo/ })).not.toBeInTheDocument();
  });

  it.each(["sending", "attaching"])("goes on after leaving and coming back while %s again", async (phase) => {
    const { section, state, uploads } = await open([]);
    await section.findByText(/Nenhum arquivo ainda/);
    uploads.failPart = () => "network";
    await userEvent.upload(await chooser(), fileOf(500, "orcamento.pdf"));
    const again = await section.findByRole("button", { name: "Tentar de novo o envio de orcamento.pdf" });
    uploads.failPart = () => null;
    const parts = uploads.partCalls.length;
    if (phase === "sending") uploads.onPart = () => (uploads.partCalls.length === parts + 1 ? never : undefined);
    else state.hold = never;
    await userEvent.click(again);
    await waitFor(() => expect(phase === "sending" ? uploads.partCalls.length : state.sent.length).toBe(phase === "sending" ? parts + 1 : 1));
    for (const text of section.getAllByText("Mantenha esta tela aberta até terminar.").slice(0, 1)) expect(text).not.toHaveClass("md:hidden");

    await userEvent.click(screen.getByRole("button", { name: "Outra tela" }));
    await pauseABit();
    expect(state.files).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    expect(await section.findByRole("button", { name: "Ver orcamento.pdf" })).toBeInTheDocument();
    expect(uploads.canceled).toEqual([]);
  });

  it("asks before Sair or a company switch while it sends, and closing the tab asks too", async () => {
    const { section, uploads } = await open([]);
    await section.findByText(/Nenhum arquivo ainda/);
    const leave = vi.fn();
    const closing = () => {
      const event = new Event("beforeunload", { cancelable: true });
      window.dispatchEvent(event);
      return event.defaultPrevented;
    };
    const part = gate();
    uploads.onPart = () => part.wait;
    await userEvent.upload(await chooser(), [fileOf(500, "orcamento.pdf"), fileOf(300, "nota.pdf")]);
    await waitFor(() => expect(uploads.partCalls).toHaveLength(1));

    act(() => leavePage(leave));
    const question = within(await screen.findByRole("alertdialog", { name: "Sair sem terminar o envio?" }));
    expect(question.getByText("O envio para. Para continuar, abra esta tarefa de novo e escolha o mesmo arquivo.")).toBeInTheDocument();
    expect(leave).not.toHaveBeenCalled();
    expect(closing()).toBe(true);
    await userEvent.click(question.getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(leave).not.toHaveBeenCalled();

    act(() => leavePage(leave));
    await userEvent.click(await screen.findByRole("button", { name: "Sair desta tela" }));
    expect(leave).toHaveBeenCalledOnce();

    part.open();
    expect(await section.findByRole("button", { name: "Ver nota.pdf" })).toBeInTheDocument();
    act(() => leavePage(leave));
    expect(leave).toHaveBeenCalledTimes(2);
    expect(closing()).toBe(false);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("doesn't ask on another screen after leaving by a link", async () => {
    const { section, uploads } = await open([]);
    await section.findByText(/Nenhum arquivo ainda/);
    uploads.onPart = () => never;
    await userEvent.upload(await chooser(), fileOf(500, "orcamento.pdf"));
    await waitFor(() => expect(uploads.partCalls).toHaveLength(1));
    await userEvent.click(screen.getByRole("button", { name: "Outra tela" }));
    const leave = vi.fn();
    act(() => leavePage(leave));
    expect(leave).toHaveBeenCalledOnce();
  });

  it("stops for good when the screen is left in the middle, keeping what was sent on the server", async () => {
    const { section, state, uploads, unmount } = await open([]);
    await section.findByText(/Nenhum arquivo ainda/);
    const part = gate();
    uploads.onPart = () => part.wait;
    await userEvent.upload(await chooser(), fileOf(PART_SIZE + 10, "orcamento.pdf"));
    await waitFor(() => expect(uploads.partCalls).toHaveLength(1));
    unmount();
    part.open();
    await pauseABit();
    expect(uploads.partCalls).toHaveLength(1);
    expect(state.sent).toEqual([]);
    expect(uploads.canceled).toEqual([]);
  });

  it("sends nothing more after Sair", async () => {
    const { section, state, uploads } = await open([]);
    await section.findByText(/Nenhum arquivo ainda/);
    const part = gate();
    uploads.onPart = () => part.wait;
    await userEvent.upload(await chooser(), fileOf(PART_SIZE + 10, "orcamento.pdf"));
    await waitFor(() => expect(uploads.partCalls).toHaveLength(1));
    await userEvent.click(screen.getByRole("button", { name: "Sair" }));
    part.open();
    await pauseABit();
    expect(uploads.partCalls).toHaveLength(1);
    expect(state.sent).toEqual([]);
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("ends in the company it began in when another one is chosen meanwhile", async () => {
    const { section, state, uploads } = await open([]);
    await section.findByText(/Nenhum arquivo ainda/);
    const part = gate();
    uploads.onPart = () => part.wait;
    await userEvent.upload(await chooser(), fileOf(PART_SIZE + 10, "orcamento.pdf"));
    await waitFor(() => expect(uploads.partCalls).toHaveLength(1));
    act(() => setActiveCompanyId(OTHER));
    part.open();
    await waitFor(() => expect(state.companies).toEqual([COMPANY]));
    expect(new Set(uploads.partCalls.map(({ company }) => company))).toEqual(new Set([COMPANY]));
  });

  it("lets a reader see the files but not send, and shows no empty block", async () => {
    const { section } = await open([aFile({ kind: "photo", name: "praia.jpg", removable: false })], {}, ["task:read"]);
    expect(await section.findByRole("button", { name: "Ver praia.jpg" })).toBeInTheDocument();
    expect(screen.queryByLabelText("Adicionar arquivo")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Tirar foto" })).not.toBeInTheDocument();
  });

  it("puts the focus on the heading when the only file, open in the viewer, is removed meanwhile", async () => {
    const { state, section, queryClient } = await open([aFile({ kind: "photo", name: "praia.jpg" })]);
    await userEvent.click(await section.findByRole("button", { name: "Ver praia.jpg" }));
    expect(await screen.findByRole("dialog", { name: "Foto 1 de 1" })).toBeInTheDocument();
    state.files = [];
    void queryClient.invalidateQueries();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(section.getByRole("heading", { name: "Arquivos" })).toHaveFocus());
  });

  it("says the list failed and reads it again", async () => {
    serveMe();
    serveTask(aTask({ caller_is_responsible: true }));
    const state = serveFiles([aFile()]);
    state.refuse = failed;
    renderPage(<TaskPage id={TASK_ID} />, restrictedTo());
    const section = within(await screen.findByRole("region", { name: "Arquivos" }));
    expect(await section.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    state.refuse = null;
    await userEvent.click(section.getByRole("button", { name: "Tentar de novo" }));
    expect(await section.findByText("orcamento.pdf")).toBeInTheDocument();
  });

  it("sends the photo taken with the button of the phone's bar", async () => {
    const { section, container, state } = await open([]);
    await section.findByText(/Nenhum arquivo ainda/);
    const bar = within(screen.getByRole("group", { name: "Ações da tarefa" }));
    expect(bar.getByRole("button", { name: "Tirar foto" })).toBeInTheDocument();
    const camera = container.querySelector<HTMLInputElement>("input[capture]");
    if (!camera) throw new Error("no camera");
    await userEvent.upload(camera, fileOf(300, "image.png", "image/png"));
    await waitFor(() => expect(state.sent).toEqual([{ upload_id: expect.any(String), file_name: "image.jpg" }]));
  });
});
