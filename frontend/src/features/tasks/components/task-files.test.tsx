import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { serveUploads } from "@/test/msw/uploads";
import { restrictedTo } from "@/test/render";
import { fileOf, shortenPartRetries } from "@/test/uploads";

import type { TaskFile } from "../api/files";
import type { Task } from "../api/tasks";
import { TASK_ID, aFile, aTask } from "../test/factories";
import { errorJson, serveMe, wire } from "../test/helpers";
import { renderPage, serveTask } from "../test/render-page";
import { TaskPage } from "./task-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("@/lib/media", async (original) => ({
  ...(await original<typeof import("@/lib/media")>()),
  reducePhoto: async () => new File(["jpeg"], "foto.jpg", { type: "image/jpeg" }),
}));
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const failed = () => HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 });

function serveFiles(initial: TaskFile[]) {
  const state = {
    files: initial,
    sent: [] as unknown[],
    removed: [] as string[],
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
      const refused = state.refuse?.();
      if (refused) return response.untyped(refused);
      const added = aFile({ id: `n${state.sent.length}`, name: body.file_name ?? null });
      state.files = [...state.files, added];
      return response(201).json(wire({ data: added }));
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

async function open(files: TaskFile[], task: Partial<Task> = { caller_is_responsible: true }, permissions: string[] = []) {
  serveMe();
  serveTask(aTask(task));
  const state = serveFiles(files);
  const uploads = serveUploads();
  const view = renderPage(<TaskPage id={TASK_ID} />, restrictedTo(...permissions));
  const section = await screen.findByRole("region", { name: "Arquivos" });
  return { state, uploads, section: within(section), ...view };
}

const chooser = () => screen.findByLabelText<HTMLInputElement>("Adicionar arquivo");

describe("TaskFiles", () => {
  beforeEach(() => {
    shortenPartRetries();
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
  });

  it("lets a reader see the files but not send, and shows no empty block", async () => {
    const { section } = await open([aFile({ kind: "photo", name: "praia.jpg", removable: false })], {}, ["task:read"]);
    expect(await section.findByRole("button", { name: "Ver praia.jpg" })).toBeInTheDocument();
    expect(screen.queryByLabelText("Adicionar arquivo")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Tirar foto" })).not.toBeInTheDocument();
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
