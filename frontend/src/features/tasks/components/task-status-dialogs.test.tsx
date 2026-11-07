import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { HttpResponse, http as mswHttp } from "msw";

import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import type { ChangeTaskStatusBody, Task } from "../api/tasks";
import { aTask, PEDRO } from "../test/factories";
import { errorJson, serveMe } from "../test/helpers";
import { TaskStatusDialogs, statusActionsFor, statusAnnouncement, type StatusAction } from "./task-status-dialogs";

function serveStatus(answer: (body: ChangeTaskStatusBody) => { status: number; body: unknown }) {
  const bodies: ChangeTaskStatusBody[] = [];
  server.use(
    http.post("/tasks/{id}/status", async ({ request, response }) => {
      const body = (await request.json()) as ChangeTaskStatusBody;
      bodies.push(body);
      const result = answer(body);
      return response.untyped(Response.json(result.body, { status: result.status }));
    }),
  );
  return bodies;
}

function Harness({
  task,
  action,
  onChanged,
  onGone,
  onRefresh,
}: {
  task: Task;
  action: StatusAction;
  onChanged?: () => void;
  onGone?: () => void;
  onRefresh?: () => void;
}) {
  const [dialog, setDialog] = useState<StatusAction | null>(action);
  return (
    <>
      <button type="button" onClick={() => setDialog(action)}>
        abrir
      </button>
      <TaskStatusDialogs
        task={task}
        dialog={dialog}
        onClose={() => setDialog(null)}
        onChanged={onChanged}
        onGone={onGone}
        onRefresh={onRefresh}
      />
    </>
  );
}

describe("statusActionsFor", () => {
  const responsible = { canUpdate: false };
  const stranger = { canUpdate: false };
  const manager = { canUpdate: true };

  it("lets a responsible start, conclude and go back, never cancel or reopen", () => {
    expect(statusActionsFor(aTask({ status: "to_do", caller_is_responsible: true }), responsible)).toEqual(["start", "conclude"]);
    expect(statusActionsFor(aTask({ status: "in_progress", caller_is_responsible: true }), responsible)).toEqual(["conclude", "back_to_do"]);
    expect(statusActionsFor(aTask({ status: "done", caller_is_responsible: true }), responsible)).toEqual([]);
  });

  it("gives nothing to someone who is neither responsible nor allowed", () => {
    expect(statusActionsFor(aTask(), stranger)).toEqual([]);
  });

  it("lets task:update cancel open tasks and reopen closed ones", () => {
    expect(statusActionsFor(aTask({ status: "to_do" }), manager)).toEqual(["start", "conclude", "cancel"]);
    expect(statusActionsFor(aTask({ status: "done" }), manager)).toEqual(["reopen"]);
    expect(statusActionsFor(aTask({ status: "canceled" }), manager)).toEqual(["reopen"]);
  });
});

describe("statusAnnouncement", () => {
  it("names the task's number in the polite status", () => {
    expect(statusAnnouncement(aTask(), "conclude")).toBe("Tarefa 12 concluída.");
    expect(statusAnnouncement(aTask(), "back_to_do")).toBe("Tarefa 12 voltou para A fazer.");
  });
});

describe("TaskStatusDialogs", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-10-17T13:00:00Z") });
    vi.spyOn(notify, "success");
    vi.spyOn(notify, "error");
    serveMe();
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("starts a task with one confirmation", async () => {
    const user = userEvent.setup();
    const changed = vi.fn();
    const bodies = serveStatus(() => ({ status: 200, body: { data: aTask({ status: "in_progress" }) } }));
    renderInCompany(<Harness task={aTask()} action="start" onChanged={changed} />);
    expect(await screen.findByRole("alertdialog", { name: "Iniciar a tarefa nº 12?" })).toBeInTheDocument();
    expect(screen.getByText("Trocar lâmpada da moega. Ela passa para Em andamento.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Iniciar" }));
    await waitFor(() => expect(changed).toHaveBeenCalled());
    expect(bodies).toEqual([{ status: "in_progress" }]);
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Tarefa iniciada."));
  });

  it("concludes today without sending a date", async () => {
    const user = userEvent.setup();
    const bodies = serveStatus(() => ({ status: 200, body: { data: aTask({ status: "done" }) } }));
    renderInCompany(<Harness task={aTask()} action="conclude" />);
    const dialog = await screen.findByRole("dialog", { name: "Concluir a tarefa nº 12?" });
    expect(dialog).toHaveTextContent("17/10/2026 (hoje)");
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Concluir tarefa" }));
    await waitFor(() => expect(bodies).toEqual([{ status: "done" }]));
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Tarefa concluída."));
  });

  it("sends another date and refuses a future one", async () => {
    const user = userEvent.setup();
    const bodies = serveStatus(() => ({ status: 200, body: { data: aTask({ status: "done" }) } }));
    renderInCompany(<Harness task={aTask()} action="conclude" />);
    await user.click(await screen.findByRole("button", { name: "Outra data" }));
    const date = screen.getByLabelText("Concluída em");
    await user.clear(date);
    await user.type(date, "18/10/2026");
    await user.click(screen.getByRole("button", { name: "Concluir tarefa" }));
    expect(await screen.findByText("A data de conclusão não pode ser no futuro.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await user.clear(date);
    await user.type(date, "16/10/2026");
    await user.click(screen.getByRole("button", { name: "Concluir tarefa" }));
    await waitFor(() => expect(bodies).toEqual([{ status: "done", concluded_on: "2026-10-16" }]));
  });

  it("puts the API's date error under the field, revealing it", async () => {
    const user = userEvent.setup();
    serveStatus(() => ({
      status: 422,
      body: errorJson("invalid", "A data de conclusão não pode ser no futuro.", "concluded_on"),
    }));
    renderInCompany(<Harness task={aTask()} action="conclude" />);
    await user.click(await screen.findByRole("button", { name: "Concluir tarefa" }));
    expect(await screen.findByText("A data de conclusão não pode ser no futuro.")).toBeInTheDocument();
    expect(screen.getByLabelText("Concluída em")).toBeInTheDocument();
  });

  it("cancels only with a reason", async () => {
    const user = userEvent.setup();
    const bodies = serveStatus(() => ({ status: 200, body: { data: aTask({ status: "canceled" }) } }));
    renderInCompany(<Harness task={aTask()} action="cancel" />);
    await screen.findByRole("dialog", { name: "Cancelar a tarefa nº 12?" });
    expect(screen.getByRole("button", { name: "Voltar" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Cancelar tarefa" }));
    expect(await screen.findByText("Informe o motivo do cancelamento.")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Motivo do cancelamento"), "Pedido em duplicidade");
    await user.click(screen.getByRole("button", { name: "Cancelar tarefa" }));
    await waitFor(() => expect(bodies).toEqual([{ status: "canceled", reason: "Pedido em duplicidade" }]));
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Tarefa cancelada."));
  });

  it("shows task_concluded inside the cancel dialog with Fechar", async () => {
    const user = userEvent.setup();
    serveStatus(() => ({
      status: 422,
      body: errorJson("task_concluded", "Uma tarefa concluída não pode ser cancelada. Reabra a tarefa antes."),
    }));
    renderInCompany(<Harness task={aTask()} action="cancel" />);
    await user.type(await screen.findByLabelText("Motivo do cancelamento"), "Já feita");
    await user.click(screen.getByRole("button", { name: "Cancelar tarefa" }));
    expect(
      await screen.findByText("Uma tarefa concluída não pode ser cancelada. Reabra a tarefa antes."),
    ).toBeInTheDocument();
    await user.click(screen.getAllByRole("button", { name: "Fechar" })[0]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("reopens a concluded task saying the date is cleared", async () => {
    const user = userEvent.setup();
    const bodies = serveStatus(() => ({ status: 200, body: { data: aTask({ status: "to_do" }) } }));
    renderInCompany(<Harness task={aTask({ status: "done", concluded_on: "2026-10-16" })} action="reopen" />);
    expect(
      await screen.findByText("Trocar lâmpada da moega. Ela volta para A fazer e a data de conclusão é apagada."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Reabrir tarefa" }));
    await waitFor(() => expect(bodies).toEqual([{ status: "to_do" }]));
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Tarefa reaberta."));
  });

  it("sends a task in progress back to A fazer", async () => {
    const user = userEvent.setup();
    const bodies = serveStatus(() => ({ status: 200, body: { data: aTask({ status: "to_do" }) } }));
    renderInCompany(<Harness task={aTask({ status: "in_progress" })} action="back_to_do" />);
    expect(await screen.findByRole("alertdialog", { name: "Voltar a tarefa nº 12 para A fazer?" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Voltar para A fazer" }));
    await waitFor(() => expect(bodies).toEqual([{ status: "to_do" }]));
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Tarefa voltou para A fazer."));
  });

  it("reopens a canceled task saying the reason is cleared", async () => {
    const user = userEvent.setup();
    const bodies = serveStatus(() => ({ status: 200, body: { data: aTask({ status: "to_do" }) } }));
    renderInCompany(<Harness task={aTask({ status: "canceled", cancel_reason: "Duplicada" })} action="reopen" />);
    expect(
      await screen.findByText("Trocar lâmpada da moega. Ela volta para A fazer e o motivo do cancelamento é apagado."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Reabrir tarefa" }));
    await waitFor(() => expect(bodies).toEqual([{ status: "to_do" }]));
  });

  it("shows a 409 inside the dialog with Atualizar, which closes it and reads the task again", async () => {
    const user = userEvent.setup();
    const refresh = vi.fn();
    serveStatus(() => ({ status: 409, body: errorJson("conflict", "A tarefa mudou enquanto você editava.") }));
    renderInCompany(<Harness task={aTask()} action="start" onRefresh={refresh} />);
    await user.click(await screen.findByRole("button", { name: "Iniciar" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(await within(dialog).findByText("A tarefa mudou enquanto você editava.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(refresh).toHaveBeenCalled();
  });

  it("shows a 409 in the conclude dialog with Atualizar", async () => {
    const user = userEvent.setup();
    const refresh = vi.fn();
    serveStatus(() => ({ status: 409, body: errorJson("conflict", "A tarefa mudou enquanto você editava.") }));
    renderInCompany(<Harness task={aTask()} action="conclude" onRefresh={refresh} />);
    await user.click(await screen.findByRole("button", { name: "Concluir tarefa" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A tarefa mudou enquanto você editava.");
    await user.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(refresh).toHaveBeenCalled();
  });

  it("closes on a 404 and tells the page the task is gone", async () => {
    const user = userEvent.setup();
    const gone = vi.fn();
    serveStatus(() => ({ status: 404, body: errorJson("not_found", "Registro não encontrado.") }));
    renderInCompany(<Harness task={aTask()} action="conclude" onGone={gone} />);
    await user.click(await screen.findByRole("button", { name: "Concluir tarefa" }));
    await waitFor(() => expect(gone).toHaveBeenCalled());
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("keeps the dialog open with a toast on a network failure", async () => {
    const user = userEvent.setup();
    server.use(mswHttp.post(`${API_URL}/tasks/:id/status`, () => HttpResponse.error()));
    renderInCompany(<Harness task={aTask()} action="conclude" />);
    await user.click(await screen.findByRole("button", { name: "Concluir tarefa" }));
    await waitFor(() =>
      expect(notify.error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo."),
    );
    expect(screen.getByRole("dialog", { name: "Concluir a tarefa nº 12?" })).toBeInTheDocument();
  });

  it("closes and warns when the API answers 403", async () => {
    const user = userEvent.setup();
    serveStatus(() => ({ status: 403, body: errorJson("forbidden", "Você não tem permissão para esta ação.") }));
    renderInCompany(<Harness task={aTask({ status: "in_progress", responsibles: [PEDRO], caller_is_responsible: true })} action="back_to_do" />);
    await user.click(await screen.findByRole("button", { name: "Voltar para A fazer" }));
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });
});
