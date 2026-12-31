import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { KEY_LIFE_MS } from "@/lib/api/register-key";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { ALREADY_SAVED, formAlert } from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import type { Task } from "../api/tasks";
import type { TimelineEntry } from "../api/timeline";
import { EMPLOYEE_LUIZ, EMPLOYEE_PEDRO, TASK_ID, aComment, aTask, anEntry, theComment } from "../test/factories";
import { errorJson, serveMe, wire } from "../test/helpers";
import { renderPage, serveTask } from "../test/render-page";
import { TaskPage } from "./task-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const PAGE = 2;
const failed = () => HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 });
const conflict = () => HttpResponse.json(errorJson("conflict", "Este registro foi alterado por outra pessoa."), { status: 409 });

function serveTimeline(initial: TimelineEntry[]) {
  const state = {
    entries: initial,
    sent: [] as unknown[],
    refuse: null as ((method: string) => Response | null) | null,
  };
  const answer = (request: Request) => state.refuse?.(request.method) ?? null;
  server.use(
    http.get("/tasks/{id}/timeline", ({ request, response }) => {
      const refused = answer(request);
      if (refused) return response.untyped(refused);
      const from = Number(new URL(request.url).searchParams.get("after") ?? 0);
      const end = from + PAGE;
      return response(200).json(
        wire({ data: state.entries.slice(from, end), next_cursor: end < state.entries.length ? String(end) : null }),
      );
    }),
    http.post("/tasks/{id}/comments", async ({ request, response }) => {
      const refused = answer(request);
      if (refused) return response.untyped(refused);
      const { text = "" } = await request.json();
      state.sent.push({ text });
      const added = aComment(`c${state.sent.length}`, text, {}, true);
      state.entries = [added, ...state.entries];
      return response(201).json(wire({ data: theComment(added) }));
    }),
    http.patch("/tasks/{id}/comments/{comment_id}", async ({ params, request, response }) => {
      const { text = "", seen_text } = await request.json();
      state.sent.push({ text, seen_text });
      const refused = answer(request);
      if (refused) return response.untyped(refused);
      const corrected = aComment(params.comment_id, text, {}, true);
      corrected.comment = { text, edited_at: "2026-10-17T12:00:00Z", editable: true };
      state.entries = state.entries.map((entry) => (entry.id === params.comment_id ? corrected : entry));
      return response(200).json(wire({ data: theComment(corrected) }));
    }),
  );
  return state;
}

async function open(entries: TimelineEntry[], task: Partial<Task> = { caller_is_responsible: true }, permissions: string[] = []) {
  serveMe();
  serveTask(aTask(task));
  const state = serveTimeline(entries);
  const view = renderPage(<TaskPage id={TASK_ID} />, restrictedTo(...permissions));
  const section = await screen.findByRole("region", { name: "Histórico" });
  return { state, section: within(section), ...view };
}

describe("TaskTimeline", () => {
  beforeEach(() => {
    vi.spyOn(notify, "success");
  });

  it("says who did each thing, and invents no name for what was made before (AC-27, AC-28)", async () => {
    const { section, container } = await open([
      anEntry({ kind: "status", id: "s2", integration: true, status: { from: "in_progress", to: "done" } }),
      anEntry({ kind: "status", id: "s1", author: EMPLOYEE_LUIZ, status: { from: "to_do", to: "in_progress" } }),
    ]);
    expect(await section.findByText("Integração concluiu a tarefa")).toBeInTheDocument();
    expect(section.getByText("Luiz Rocha (sem acesso) mudou de A fazer para Em andamento")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("shows an old task's creation and conclusion with their dates only", async () => {
    const { section } = await open([
      anEntry({ kind: "concluded", at: "2026-10-19T02:59:59.999999Z", concluded_on: "2026-10-18" }),
      anEntry(),
    ]);
    const [concluded, created] = await section.findAllByRole("listitem");
    expect(concluded).toHaveTextContent(/^Tarefa concluída18\/10\/2026$/);
    expect(created).toHaveTextContent(/^Tarefa criada/);
  });

  it("keeps an observation's situation, files, opened task and link", async () => {
    vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:foto");
    vi.spyOn(URL, "revokeObjectURL").mockReturnValue(undefined);
    const asked: string[] = [];
    server.use(
      http.get("/observations/{id}/attachments/{attachment_id}/preview", ({ params, response }) => {
        asked.push(`${params.id} ${params.attachment_id}`);
        return response.untyped(new HttpResponse("jpeg", { headers: { "Content-Type": "image/jpeg" } }));
      }),
    );
    const { section, container } = await open([
      anEntry({
        kind: "observation",
        id: "o1",
        author: EMPLOYEE_PEDRO,
        observation: {
          date: "2026-10-17",
          sector: null,
          point: "telhado",
          text: "Ver https://loja.example/telha",
          situation: "severe",
          attachments: [{ id: "a1", kind: "photo" }, { id: "a2", kind: "video" }],
          opened_task: { id: "t9", number: 9 },
        },
      }),
    ]);
    expect(await section.findByText("Pedro Lima registrou uma observação")).toBeInTheDocument();
    expect(section.getByText("Grave")).toBeInTheDocument();
    expect(section.getByText("Fotos e vídeos (2)")).toBeInTheDocument();
    await waitFor(() => expect(asked).toEqual(["o1 a1"]));
    await waitFor(() => expect(container.querySelectorAll('img[src="blob:foto"]')).toHaveLength(1));
    expect(section.getByRole("link", { name: /loja\.example/ })).toHaveAttribute("rel", "noopener noreferrer");
    expect(section.getByRole("link", { name: "Abriu a tarefa nº 9" })).toHaveAttribute("href", "/tarefas/t9");
    expect(section.getByRole("link", { name: "Ver a observação de 17/10/2026" })).toHaveAttribute("href", "/tarefas/observacoes/o1");
  });

  it("adds a comment and clears the field (AC-23)", async () => {
    const { section, state } = await open([anEntry()]);
    const field = section.getByRole("textbox", { name: "Escreva um comentário" });
    await userEvent.click(section.getByRole("button", { name: "Comentar" }));
    expect(await section.findByText("Escreva o comentário.")).toBeInTheDocument();
    await userEvent.type(field, "  Entrega na terça ");
    await userEvent.click(section.getByRole("button", { name: "Comentar" }));

    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Comentário adicionado."));
    await waitFor(() => expect(section.getAllByRole("listitem")[0]).toHaveTextContent(/João Silva.*Entrega na terça/));
    expect(state.sent).toEqual([{ text: "Entrega na terça" }]);
    await waitFor(() => expect(field).toHaveValue(""));
  });

  it("keeps the typed text when the comment is refused", async () => {
    const { section, state } = await open([anEntry()]);
    await section.findByText("Tarefa criada");
    state.refuse = (method) => (method === "POST" ? failed() : null);
    const field = section.getByRole("textbox", { name: "Escreva um comentário" });
    await userEvent.type(field, "Entrega na terça");
    await userEvent.click(section.getByRole("button", { name: "Comentar" }));
    await waitFor(() => expect(field).toBeEnabled());
    expect(field).toHaveValue("Entrega na terça");
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("corrects only the caller's own comment, from what the screen showed (AC-24)", async () => {
    const { section, state } = await open([aComment("c1", "Terça", {}, true), aComment("c2", "Do Pedro", { author: EMPLOYEE_PEDRO })]);
    await section.findByText("Do Pedro");
    const edit = section.getByRole("button", { name: /^Editar o comentário/ });
    await userEvent.click(edit);
    let dialog = within(await screen.findByRole("dialog", { name: "Editar comentário" }));
    await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(state.sent).toEqual([]);

    await userEvent.click(edit);
    dialog = within(await screen.findByRole("dialog"));
    const field = dialog.getByRole("textbox", { name: "Comentário" });
    await userEvent.clear(field);
    await userEvent.type(field, "Quarta");
    await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));

    expect(await section.findByText("Quarta")).toBeInTheDocument();
    expect(section.getByText(/ · Editado$/)).toBeInTheDocument();
    expect(state.sent).toEqual([{ text: "Quarta", seen_text: "Terça" }]);
    expect(edit).toHaveFocus();
  });

  it("keeps the correction typed when the comment changed meanwhile, and reads it again", async () => {
    const { section, state } = await open([aComment("c1", "Terça", {}, true)]);
    await userEvent.click(await section.findByRole("button", { name: /^Editar o comentário/ }));
    const dialog = within(await screen.findByRole("dialog"));
    const field = dialog.getByRole("textbox", { name: "Comentário" });
    await userEvent.clear(field);
    await userEvent.type(field, "Quarta");
    state.entries = [aComment("c1", "Quinta", {}, true)];
    state.refuse = (method) => (method === "PATCH" ? conflict() : null);
    await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(state.sent).toHaveLength(1));
    expect(await dialog.findByText("Texto atual: Quinta")).toBeInTheDocument();
    expect(field).toHaveValue("Quarta");

    state.refuse = null;
    await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));
    expect(await section.findByText("Quarta")).toBeInTheDocument();
    expect(state.sent.at(-1)).toEqual({ text: "Quarta", seen_text: "Quinta" });
  });

  it.each([
    ["typing over it", "Quarta", { text: "Quarta", seen_text: "Terça" }],
    ["without typing", null, null],
  ])("never saves over a correction read behind the open dialog, %s", async (_name, typed, sent) => {
    const { section, state, queryClient } = await open([aComment("c1", "Terça", {}, true)]);
    await userEvent.click(await section.findByRole("button", { name: /^Editar o comentário/ }));
    const dialog = within(await screen.findByRole("dialog"));
    const field = dialog.getByRole("textbox", { name: "Comentário" });
    state.entries = [aComment("c1", "Quinta", {}, true)];
    await act(() => queryClient.refetchQueries());
    expect(await screen.findByText("Quinta")).toBeInTheDocument();
    if (typed) {
      await userEvent.clear(field);
      await userEvent.type(field, typed);
      state.refuse = (method) => (method === "PATCH" ? conflict() : null);
    }
    await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));
    if (typed) {
      await waitFor(() => expect(state.sent).toEqual([sent]));
      await waitFor(() => expect(field).toBeEnabled());
      expect(field).toHaveValue(typed);
    } else {
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(state.sent).toEqual([]);
    }
    expect(screen.getByText("Quinta")).toBeInTheDocument();
  });

  it("tells what happened to the files, without a removed one's name (AC-27)", async () => {
    const { section } = await open([
      anEntry({ kind: "file_removed", id: "f1", author: EMPLOYEE_LUIZ, file: { kind: "pdf", name: null } }),
      anEntry({ kind: "file_added", id: "f1", author: EMPLOYEE_LUIZ, file: { kind: "pdf", name: null } }),
    ]);
    expect(await section.findByText("Luiz Rocha (sem acesso) removeu um arquivo")).toBeInTheDocument();
    expect(section.getByText("Luiz Rocha (sem acesso) adicionou um arquivo")).toBeInTheDocument();
  });

  it("names a file sent and says a photo was added", async () => {
    const { section } = await open([
      anEntry({ kind: "file_added", id: "f1", author: EMPLOYEE_LUIZ, file: { kind: "word", name: "orçamento.docx" } }),
      anEntry({ kind: "file_added", id: "f2", author: EMPLOYEE_LUIZ, file: { kind: "photo", name: "image.jpg" } }),
    ]);
    expect(await section.findByText("Luiz Rocha (sem acesso) adicionou o arquivo orçamento.docx")).toBeInTheDocument();
    expect(section.getByText("Luiz Rocha (sem acesso) adicionou uma foto")).toBeInTheDocument();
  });

  it("sends a comment again with the same key when its answer is lost, and it enters once", async () => {
    const { section, state } = await open([anEntry()]);
    await section.findByText("Tarefa criada");
    const keys: (string | null)[] = [];
    server.use(
      http.post("/tasks/{id}/comments", async ({ request, response }) => {
        keys.push(request.headers.get("Idempotency-Key"));
        const { text = "" } = await request.json();
        const written = aComment(`c${keys.length}`, text, {}, true);
        if (keys.length > 1) {
          const body = wire({ data: theComment(written) });
          return keys.at(-1) === keys[0] ? response(200).json(body) : response(201).json(body);
        }
        state.entries = [written, ...state.entries];
        return response.untyped(HttpResponse.error());
      }),
    );
    const field = section.getByRole("textbox", { name: "Escreva um comentário" });
    await userEvent.type(field, "Entrega na terça");
    await userEvent.click(section.getByRole("button", { name: "Comentar" }));

    expect(await section.findByRole("alert")).toHaveTextContent(
      "Envie de novo: se já foi salvo, nada será duplicado.",
    );
    expect(section.getAllByRole("listitem")[0]).toHaveTextContent(/Entrega na terça/);
    expect(field).toHaveValue("Entrega na terça");
    expect(notify.success).not.toHaveBeenCalled();

    for (const sent of [2, 3]) {
      await userEvent.click(section.getByRole("button", { name: "Comentar" }));
      await waitFor(() => expect(keys).toHaveLength(sent));
      await waitFor(() => expect(formAlert()).toHaveFocus());
      expect(formAlert()).toHaveTextContent(ALREADY_SAVED);
    }
    expect(field).toHaveValue("Entrega na terça");
    expect(notify.success).not.toHaveBeenCalled();
    expect(section.getAllByRole("listitem")).toHaveLength(2);

    await userEvent.click(section.getByRole("button", { name: "Registrar outro" }));
    await waitFor(() => expect(field).toHaveValue(""));
    expect(notify.success).toHaveBeenCalledTimes(1);
    expect(keys[0]).toMatch(/^[0-9a-f-]{36}$/);
    expect(new Set(keys.slice(0, 3)).size).toBe(1);
    expect(keys[3]).not.toBe(keys[0]);
  });

  it("sends another text with a new key after the first was saved with its answer lost", async () => {
    const { section } = await open([anEntry()]);
    const keys: (string | null)[] = [];
    server.use(
      http.post("/tasks/{id}/comments", async ({ request, response }) => {
        keys.push(request.headers.get("Idempotency-Key"));
        const { text = "" } = await request.json();
        if (keys.length === 1) return response.untyped(HttpResponse.error());
        if (keys[keys.length - 1] === keys[0]) {
          const body = errorJson("idempotency_key_reused", "O registro anterior já foi salvo. Confira na lista antes de registrar outro.");
          return response.untyped(HttpResponse.json(body, { status: 422 }));
        }
        return response(201).json(wire({ data: theComment(aComment("c2", text, {}, true)) }));
      }),
    );
    const field = section.getByRole("textbox", { name: "Escreva um comentário" });
    const send = section.getByRole("button", { name: "Comentar" });
    await userEvent.type(field, "Terça");
    await userEvent.click(send);
    await section.findByText(/nada será duplicado/);
    await userEvent.type(field, " cedo");
    await userEvent.click(send);
    expect(await section.findByText(/O registro anterior já foi salvo/)).toBeInTheDocument();
    await userEvent.click(section.getByRole("button", { name: "Registrar outro" }));
    await waitFor(() => expect(field).toHaveValue(""));
    expect(keys).toHaveLength(3);
    expect(keys[2]).not.toBe(keys[0]);
  });

  it("lets the person write again, with a new key, after a key kept for days", async () => {
    const { section } = await open([anEntry()]);
    const keys: (string | null)[] = [];
    server.use(
      http.post("/tasks/{id}/comments", async ({ request, response }) => {
        keys.push(request.headers.get("Idempotency-Key"));
        const { text = "" } = await request.json();
        if (keys.length === 1) return response.untyped(HttpResponse.error());
        return response(201).json(wire({ data: theComment(aComment("c2", text, {}, true)) }));
      }),
    );
    const field = section.getByRole("textbox", { name: "Escreva um comentário" });
    const send = section.getByRole("button", { name: "Comentar" });
    await userEvent.type(field, "Terça");
    await userEvent.click(send);
    await section.findByText(/nada será duplicado/);
    const clock = vi.spyOn(Date, "now").mockReturnValue(Date.now() + KEY_LIFE_MS + 60_000);
    await userEvent.click(send);
    expect(await section.findByText(/Confira na lista antes de registrar outro/)).toBeInTheDocument();
    expect(field).toHaveValue("Terça");
    expect(keys).toHaveLength(1);
    await userEvent.click(section.getByRole("button", { name: "Registrar outro" }));
    await waitFor(() => expect(field).toHaveValue(""));
    clock.mockRestore();
    expect(keys[1]).not.toBe(keys[0]);
  });

  it("shows more on request, moves the focus to the first new one, and survives a failed page", async () => {
    const texts = ["Um", "Dois", "Três"];
    const { section, state } = await open(texts.map((text, index) => aComment(`c${index}`, text)));
    await section.findByText("Dois");
    state.refuse = failed;
    await userEvent.click(section.getByRole("button", { name: "Mostrar mais" }));
    expect(await section.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(section.getByText("Um")).toBeInTheDocument();

    state.refuse = null;
    await userEvent.click(section.getByRole("button", { name: "Tentar de novo" }));
    const third = await section.findByText("Três");
    await waitFor(() => expect(third.closest("li")).toHaveFocus());
    expect(section.queryByRole("button", { name: "Mostrar mais" })).not.toBeInTheDocument();
    expect(section.getAllByRole("listitem")).toHaveLength(3);
  });

  it("shows a reader the history without the field", async () => {
    const { section } = await open([aComment("c1", "Terça")], {}, ["task:read"]);
    expect(await section.findByText("Terça")).toBeInTheDocument();
    expect(section.queryByRole("textbox")).not.toBeInTheDocument();
    expect(section.queryByRole("button", { name: /Editar/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Comentar" })).not.toBeInTheDocument();
  });

  it("fails on its own and tries again", async () => {
    serveMe();
    serveTask(aTask({ caller_is_responsible: true }));
    const state = serveTimeline([aComment("c1", "Terça")]);
    state.refuse = failed;
    renderPage(<TaskPage id={TASK_ID} />, restrictedTo());
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toBeInTheDocument();
    state.refuse = null;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText("Terça")).toBeInTheDocument();
  });
});
