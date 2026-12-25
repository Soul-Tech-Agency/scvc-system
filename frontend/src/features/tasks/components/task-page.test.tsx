import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { ANA, JOAO, PEDRO, TASK_ID, aTask, anObservation, anOpenedTask } from "../test/factories";
import { errorJson, serveMe, wire } from "../test/helpers";
import { renderPage, serveTask, serveTaskObservations } from "../test/render-page";
import { TaskPage } from "./task-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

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

  it("lets a responsible with no permission read and move his task, and nothing else (AC-7)", async () => {
    serveMe(JOAO.user_id);
    serveTask(aTask({ situation: "overdue", days_late: 2, deadline: "2026-10-15", caller_is_responsible: true, responsibles: [JOAO, { ...PEDRO, member: false, status: "removed" as const }] }));
    const queries = serveTaskObservations([]);
    const { container } = renderPage(<TaskPage id={TASK_ID} />, restrictedTo());

    expect(await screen.findByRole("heading", { level: 1, name: "Trocar lâmpada da moega" })).toBeInTheDocument();
    expect(screen.getAllByText("Tarefa nº 12").length).toBeGreaterThan(0);
    expect(screen.getByText("Atrasada · 2 dias")).toBeInTheDocument();
    expect(screen.getByText("João Silva, Pedro Lima (não é mais membro)")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Minhas tarefas" })[0]).toHaveAttribute("href", "/tarefas/minhas");
    const bar = await screen.findByRole("group", { name: "Ações da tarefa" });
    expect(within(bar).getByRole("button", { name: "Iniciar" })).toBeInTheDocument();
    expect(within(bar).getByRole("link", { name: "Registrar observação" })).toHaveAttribute(
      "href",
      `/tarefas/observacoes/nova?tarefa=${TASK_ID}`,
    );
    expect(await screen.findByText(/Nenhuma observação ainda/)).toBeInTheDocument();
    expect(queries[0]?.get("task_id")).toBe(TASK_ID);
    expect(queries[0]?.get("per_page")).toBe("20");
    expect(await seriousAxeViolations(container)).toEqual([]);

    expect(await menuItems()).toEqual(["Concluir"]);
  });

  it("gives the manager edit, cancel and history, and shows a canceled task's reason", async () => {
    serveMe();
    serveTask(aTask({ status: "canceled", situation: null, cancel_reason: "Pedido em duplicidade", requester: { ...ANA, name: null } }));
    serveTaskObservations([]);
    renderPage(<TaskPage id={TASK_ID} />);

    expect(await screen.findByText("Pedido em duplicidade")).toBeInTheDocument();
    expect(screen.getByText("Cancelada")).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Ações da tarefa" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Iniciar" })).not.toBeInTheDocument();
    expect(await menuItems()).toEqual(["Editar", "Reabrir", "Ver histórico"]);
  });

  it("offers cancel to task:update on an open task and cancels it with a reason (AC-5)", async () => {
    serveMe();
    let task = aTask();
    serveTask(() => task);
    serveTaskObservations([]);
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

  it("lists the task's observations with the task each one opened", async () => {
    serveMe();
    serveTask(aTask());
    serveTaskObservations(
      [
        anObservation({
          opened_task: anOpenedTask({ id: "t9", number: 9, title: "Fixar", status: "to_do", situation: null, deadline: null, responsibles: [] }),
        }),
      ],
      25,
    );
    renderPage(<TaskPage id={TASK_ID} />);

    expect(await screen.findByRole("heading", { level: 2, name: "Observações da tarefa (25)" })).toBeInTheDocument();
    const item = screen.getByRole("listitem", { name: "Observação de Ana Souza em 17/10/2026, situação Média" });
    expect(within(item).getByText("Goteira sobre os sacos de adubo")).toBeInTheDocument();
    expect(within(item).getByRole("link", { name: "Abriu a tarefa nº 9 · A fazer" })).toHaveAttribute("href", "/tarefas/t9");
    expect(screen.getByRole("link", { name: "Ver todas" })).toHaveAttribute("href", `/tarefas/observacoes?tarefa=${TASK_ID}`);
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
    serveTaskObservations([]);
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
