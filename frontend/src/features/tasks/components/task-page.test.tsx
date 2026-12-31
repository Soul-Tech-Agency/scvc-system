import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { useTaskNoticeQuery } from "@/lib/records/task-notice";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";
import { failTheReread } from "@/test/reread";

import { ANA, JOAO, PEDRO, TASK_ID, aTask } from "../test/factories";
import { errorJson, serveMe, wire } from "../test/helpers";
import { renderPage, serveTask } from "../test/render-page";
import { TaskPage } from "./task-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function Notice() {
  return <p>{`Aviso: ${useTaskNoticeQuery().data?.total ?? "-"}`}</p>;
}

function setTabVisibility(state: DocumentVisibilityState) {
  Object.defineProperty(document, "visibilityState", { configurable: true, value: state });
  act(() => {
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
  });
}

async function menuItems() {
  await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
  const menu = await screen.findByRole("menu");
  return within(menu)
    .getAllByRole("menuitem")
    .map((item) => item.textContent);
}

describe("TaskPage", () => {
  beforeEach(() => {
    vi.spyOn(notify, "success");
  });

  afterEach(() => {
    Reflect.deleteProperty(document, "visibilityState");
  });

  it("lets a responsible with no permission read and move his task, and nothing else (AC-7)", async () => {
    serveMe(JOAO.user_id);
    serveTask(aTask({ situation: "overdue", days_late: 2, deadline: "2026-10-15", caller_is_responsible: true, responsibles: [JOAO, { ...PEDRO, member: false, status: "removed" as const }] }));
    const { container } = renderPage(<TaskPage id={TASK_ID} />, restrictedTo());

    expect(await screen.findByRole("heading", { level: 1, name: "Trocar lâmpada da moega" })).toBeInTheDocument();
    expect(screen.getAllByText("Tarefa nº 12").length).toBeGreaterThan(0);
    expect(screen.getByText("Atrasada · 2 dias")).toBeInTheDocument();
    expect(screen.getByText("João Silva, Pedro Lima (não é mais membro)")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Minhas tarefas" })[0]).toHaveAttribute("href", "/tarefas/minhas");
    const bar = await screen.findByRole("group", { name: "Ações da tarefa" });
    expect(within(bar).getByRole("button", { name: "Iniciar" })).toBeInTheDocument();
    await userEvent.click(within(bar).getByRole("button", { name: "Comentar" }));
    expect(screen.getByRole("textbox", { name: "Escreva um comentário" })).toHaveFocus();
    expect(await screen.findByText("Tarefa criada")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);

    expect(await menuItems()).toEqual(["Concluir", "Registrar observação"]);
    expect(screen.getByRole("menuitem", { name: "Registrar observação" })).toHaveAttribute(
      "href",
      `/tarefas/observacoes/nova?tarefa=${TASK_ID}`,
    );
  });

  it("gives the manager edit, cancel and history, and shows a canceled task's reason", async () => {
    serveMe();
    serveTask(aTask({ status: "canceled", situation: null, cancel_reason: "Pedido em duplicidade", requester: { ...ANA, name: null } }));
    renderPage(<TaskPage id={TASK_ID} />);

    expect(await screen.findByText("Pedido em duplicidade")).toBeInTheDocument();
    expect(screen.getByText("Cancelada")).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Ações da tarefa" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Iniciar" })).not.toBeInTheDocument();
    expect(await menuItems()).toEqual(["Registrar observação", "Editar", "Reabrir", "Ver histórico"]);
  });

  it("offers cancel to task:update on an open task and cancels it with a reason (AC-5)", async () => {
    serveMe();
    let task = aTask();
    serveTask(() => task);
    server.use(
      http.post("/tasks/{id}/status", async ({ request, response }) => {
        const body = await request.json();
        task = aTask({ status: "canceled", situation: null, cancel_reason: body.reason ?? null });
        return response(200).json(wire({ data: task }));
      }),
    );
    renderPage(<TaskPage id={TASK_ID} />, restrictedTo("task:read", "task:update"));

    await screen.findByRole("heading", { level: 1 });
    expect(await menuItems()).toEqual(["Concluir", "Editar", "Cancelar tarefa"]);
    await userEvent.click(screen.getByRole("menuitem", { name: "Cancelar tarefa" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do cancelamento" }), "Duplicada");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar tarefa" }));

    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Tarefa cancelada."));
    expect(await screen.findByText("Duplicada")).toBeInTheDocument();    expect(screen.getByText("Tarefa 12 cancelada.")).toBeInTheDocument();
  });

  it.each(["Escreva um comentário", "Novo passo"])("keeps what was typed in %s when reading the task again answers 403", async (name) => {
    serveMe();
    serveTask(aTask());
    const { queryClient } = renderPage(<TaskPage id={TASK_ID} />);
    const field = await screen.findByRole("textbox", { name });
    await userEvent.type(field, "Falta a escada");
    await failTheReread(queryClient, "/tasks/:id", 403);
    expect(field).toBeInTheDocument();
    expect(field).toHaveValue("Falta a escada");
    await userEvent.clear(field);
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("marks a new task as seen once when it opens, and reads the notice again (AC-30)", async () => {
    serveMe(JOAO.user_id);
    const seen: string[] = [];
    serveTask(() => aTask({ is_new: seen.length === 0, caller_is_responsible: true }));
    server.use(
      http.post("/tasks/{id}/seen", ({ params, response }) => {
        seen.push(params.id);
        return response(204).empty();
      }),
      http.get("/tasks/mine/notice", ({ response }) => {
        const count = seen.length === 0 ? 1 : 0;
        return response(200).json({ data: { new: count, due_today: 0, overdue: 0, total: count } });
      }),
    );
    renderPage(<><Notice /><TaskPage id={TASK_ID} /></>, restrictedTo());

    expect(await screen.findByRole("heading", { level: 1, name: "Trocar lâmpada da moega" })).toBeInTheDocument();
    expect(await screen.findByText("Aviso: 0")).toBeInTheDocument();
    expect(seen).toEqual([TASK_ID]);
  });

  it("stays on the task, without a message, when marking it as seen fails, and shows Sem área", async () => {
    serveMe(JOAO.user_id);
    vi.spyOn(notify, "error");
    let calls = 0;
    serveTask(aTask({ is_new: true, caller_is_responsible: true, area: null }));
    server.use(
      http.post("/tasks/{id}/seen", ({ response }) => {
        calls += 1;
        return response.untyped(Response.error());
      }),
    );
    renderPage(<TaskPage id={TASK_ID} />, restrictedTo());

    expect(await screen.findByText("Sem área")).toBeInTheDocument();
    await waitFor(() => expect(calls).toBe(1));
    expect(screen.getByRole("heading", { level: 1, name: "Trocar lâmpada da moega" })).toBeInTheDocument();
    expect(notify.error).not.toHaveBeenCalled();
  });

  it("waits for a hidden tab to be shown before marking the task as seen, once", async () => {
    serveMe(JOAO.user_id);
    let calls = 0;
    serveTask(aTask({ is_new: true, caller_is_responsible: true }));
    server.use(
      http.post("/tasks/{id}/seen", ({ response }) => {
        calls += 1;
        return response(204).empty();
      }),
    );
    setTabVisibility("hidden");
    renderPage(<TaskPage id={TASK_ID} />, restrictedTo());
    expect(await screen.findByText("Tarefa criada")).toBeInTheDocument();
    expect(calls).toBe(0);

    setTabVisibility("visible");
    await waitFor(() => expect(calls).toBe(1));

    setTabVisibility("hidden");
    setTabVisibility("visible");
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(calls).toBe(1);
  });

  it("never marks a task whose page was left while its tab was hidden", async () => {
    serveMe(JOAO.user_id);
    let calls = 0;
    serveTask(aTask({ is_new: true, caller_is_responsible: true }));
    server.use(
      http.post("/tasks/{id}/seen", ({ response }) => {
        calls += 1;
        return response(204).empty();
      }),
    );
    setTabVisibility("hidden");
    const { unmount } = renderPage(<TaskPage id={TASK_ID} />, restrictedTo());
    expect(await screen.findByText("Tarefa criada")).toBeInTheDocument();
    unmount();

    setTabVisibility("visible");
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(calls).toBe(0);
  });

  it("asks nothing for a task that isn't new", async () => {
    serveMe();
    let calls = 0;
    serveTask(aTask());
    server.use(
      http.post("/tasks/{id}/seen", ({ response }) => {
        calls += 1;
        return response(204).empty();
      }),
    );
    renderPage(<TaskPage id={TASK_ID} />);

    expect(await screen.findByText("Tarefa criada")).toBeInTheDocument();
    expect(calls).toBe(0);
  });

  it("answers 403 with the forbidden state, also for an id that does not exist", async () => {
    serveMe();
    server.use(
      http.get("/tasks/{id}", ({ response }) =>
        response.untyped(Response.json(errorJson("forbidden", "Você não tem permissão para esta ação."), { status: 403 })),
      ),
    );
    renderPage(<TaskPage id={TASK_ID} />, restrictedTo());

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("leaves the green button to the purchase's next step and warns about an open request (AC-13)", async () => {
    serveMe();
    serveTask(aTask({ status: "in_progress", description: "Ver https://loja.example/camera." }));
    renderPage(
      <TaskPage
        id={TASK_ID}
        renderPurchases={(task, onChange) => (
          <button type="button" onClick={() => onChange({ nextStep: true })}>
            {`Compras da ${task.number}`}
          </button>
        )}
        renderPurchaseNotice={(task) => <p>{`Aviso da ${task.number}`}</p>}
      />,
    );

    expect(await screen.findByRole("link", { name: "https://loja.example/camera (abre em outra aba)" })).toHaveAttribute("rel", "noopener noreferrer");
    const conclude = screen.getAllByRole("button", { name: "Concluir" })[0];
    expect(conclude).toHaveAttribute("data-variant", "default");
    await userEvent.click(screen.getByRole("button", { name: "Compras da 12" }));
    expect(conclude).toHaveAttribute("data-variant", "outline");
    await userEvent.click(conclude);
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getByText("Aviso da 12")).toBeInTheDocument();
    expect(dialog.getByRole("button", { name: "Concluir tarefa" })).toBeEnabled();
  });
});
