import { focusManager } from "@tanstack/react-query";
import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { Task } from "../api/tasks";
import { aTask } from "../test/factories";
import { errorJson, pageMeta, serveMe, wire } from "../test/helpers";
import { renderPage } from "../test/render-page";
import { MyTasksPage, groupTasks, openTasksText } from "./my-tasks-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const late = aTask({ id: "t1", number: 1, situation: "overdue", days_late: 2, deadline: "2026-10-15" });
const today = aTask({ id: "t7", number: 7, title: "Limpar o pátio", status: "in_progress", priority: "medium", situation: "due_today", deadline: "2026-10-17" });
const later = aTask({ id: "t3", number: 3, title: "Pintar a cerca", priority: "low", situation: "on_schedule", deadline: "2026-10-25" });
const open = aTask({ id: "t4", number: 4, title: "Revisar o trator", priority: "medium", situation: null, deadline: null });

function serveMine(pick: () => Task[]) {
  server.use(
    http.get("/tasks/mine", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      const rows = pick();
      return response(200).json(wire({ data: rows, meta: pageMeta(query, rows.length) }));
    }),
  );
}

describe("MyTasksPage", () => {
  beforeEach(() => {
    serveMe();
    vi.spyOn(notify, "success");
  });

  it("reads the list again when the window gets focus", async () => {
    let calls = 0;
    serveMine(() => {
      calls += 1;
      return [late];
    });
    renderPage(<MyTasksPage />, restrictedTo());
    await screen.findByRole("heading", { level: 2, name: "Atrasadas (1)" });
    expect(calls).toBe(1);
    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });
    await waitFor(() => expect(calls).toBe(2));
    focusManager.setFocused(undefined);
  });

  it("shows the pager only past 100 open tasks and asks for the next page", async () => {
    const pages: (string | null)[] = [];
    server.use(
      http.get("/tasks/mine", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        pages.push(query.get("page"));
        expect(query.get("per_page")).toBe("100");
        return response(200).json(wire({ data: [query.get("page") === "2" ? later : late], meta: pageMeta(query, 150) }));
      }),
    );
    renderPage(<MyTasksPage />, restrictedTo());
    await screen.findByRole("heading", { level: 2, name: "Atrasadas (1)" });
    await userEvent.click(screen.getByRole("button", { name: "Ir para a próxima página" }));
    expect(await screen.findByRole("heading", { level: 2, name: "Em dia (1)" })).toBeInTheDocument();
    expect(pages).toEqual([null, "2"]);
  });

  it("has no pager up to 100 open tasks", async () => {
    serveMine(() => [late]);
    renderPage(<MyTasksPage />, restrictedTo());
    await screen.findByRole("heading", { level: 2, name: "Atrasadas (1)" });
    expect(screen.queryByRole("button", { name: "Ir para a próxima página" })).not.toBeInTheDocument();
  });

  it("groups the open tasks in the API's order (AC-9) and names each button with its task", async () => {
    serveMine(() => [late, today, later, open]);
    const { container } = renderPage(<MyTasksPage />, restrictedTo());

    expect(await screen.findByRole("heading", { level: 2, name: "Atrasadas (1)" })).toBeInTheDocument();
    const headings = screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent);
    expect(headings).toEqual(["Atrasadas (1)", "Vencem hoje (1)", "Em dia (1)", "Sem prazo (1)"]);
    expect(screen.getByText("4 tarefas abertas")).toBeInTheDocument();

    const lateList = screen.getByRole("list", { name: "Atrasadas (1)" });
    expect(within(lateList).getByText("Atrasada · 2 dias")).toBeInTheDocument();
    expect(within(lateList).getByText("Alta")).toBeInTheDocument();
    expect(within(lateList).getByText("nº 1 · Silos e Armazenagem")).toBeInTheDocument();
    expect(within(lateList).getByText("Prazo 15/10/2026")).toBeInTheDocument();
    expect(within(lateList).getByRole("button", { name: "Iniciar a tarefa nº 1: Trocar lâmpada da moega" })).toBeInTheDocument();

    const todayList = screen.getByRole("list", { name: "Vencem hoje (1)" });
    expect(within(todayList).getByText("Em andamento")).toBeInTheDocument();
    expect(within(todayList).queryByText("Média")).not.toBeInTheDocument();
    expect(within(todayList).getByRole("button", { name: "Concluir a tarefa nº 7: Limpar o pátio" })).toBeInTheDocument();
    expect(within(screen.getByRole("list", { name: "Sem prazo (1)" })).getByText("Sem prazo")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar tarefa" })).not.toBeInTheDocument();

    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("marks a new task, names a task without an area and draws the notice of the deadlines, without marking anything as seen (AC-30, AC-31)", async () => {
    let seen = 0;
    serveMine(() => [{ ...late, is_new: true, area: null }, today]);
    server.use(
      http.get("/tasks/mine/notice", ({ response }) =>
        response(200).json({ data: { new: 1, due_today: 1, overdue: 1, total: 2 } }),
      ),
      http.post("/tasks/{id}/seen", ({ response }) => {
        seen += 1;
        return response(204).empty();
      }),
    );
    const { container } = renderPage(<MyTasksPage />, restrictedTo());

    const lateList = await screen.findByRole("list", { name: "Atrasadas (1)" });
    expect(within(lateList).getByText("Nova")).toBeInTheDocument();
    expect(within(lateList).getByText("nº 1 · Sem área")).toBeInTheDocument();
    expect(within(screen.getByRole("list", { name: "Vencem hoje (1)" })).queryByText("Nova")).not.toBeInTheDocument();
    expect(await screen.findByRole("heading", { level: 2, name: "Tarefas que precisam de você" })).toBeInTheDocument();
    expect(screen.queryByText(/nova para você/)).not.toBeInTheDocument();
    expect(screen.getByText("1 tarefa sua vence hoje")).toBeInTheDocument();
    expect(screen.getByText("1 tarefa sua está atrasada")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
    expect(seen).toBe(0);
  });

  it("keeps the list when the notice fails", async () => {
    let calls = 0;
    serveMine(() => [late]);
    server.use(
      http.get("/tasks/mine/notice", ({ response }) => {
        calls += 1;
        return response.untyped(Response.error());
      }),
    );
    renderPage(<MyTasksPage />, restrictedTo());

    expect(await screen.findByRole("heading", { level: 2, name: "Atrasadas (1)" })).toBeInTheDocument();
    await waitFor(() => expect(calls).toBe(1));
    expect(screen.queryByText("Tarefas que precisam de você")).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("starts a task with one tap and a confirmation", async () => {
    let current = late;
    serveMine(() => [current]);
    server.use(
      http.post("/tasks/{id}/status", ({ response }) => {
        current = { ...late, status: "in_progress" };
        return response(200).json(wire({ data: current }));
      }),
    );
    renderPage(<MyTasksPage />, restrictedTo());

    await userEvent.click(await screen.findByRole("button", { name: /^Iniciar a tarefa nº 1/ }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Iniciar" }));

    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Tarefa iniciada."));
    expect(await screen.findByRole("button", { name: /^Concluir a tarefa nº 1/ })).toBeInTheDocument();
    expect(screen.getByText("Tarefa 1 iniciada.")).toBeInTheDocument();
  });

  it("shows the empty state, with the register button only for task:create", async () => {
    serveMine(() => []);
    renderPage(<MyTasksPage />, restrictedTo("task:create"));

    expect(await screen.findByRole("heading", { name: "Você não tem tarefas abertas" })).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Registrar tarefa" }).length).toBeGreaterThan(0);
  });

  it("shows the API's message and retries on error", async () => {
    let fail = true;
    server.use(
      http.get("/tasks/mine", ({ request, response }) => {
        if (fail) return response.untyped(Response.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 }));
        return response(200).json(wire({ data: [late], meta: pageMeta(new URL(request.url).searchParams, 1) }));
      }),
    );
    renderPage(<MyTasksPage />, restrictedTo());

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { name: "Atrasadas (1)" })).toBeInTheDocument();
  });
});

describe("helpers", () => {
  it("counts open tasks and drops empty groups", () => {
    expect(openTasksText(1)).toBe("1 tarefa aberta");
    expect(openTasksText(5)).toBe("5 tarefas abertas");
    expect(groupTasks([later, late]).map((group) => group.id)).toEqual(["overdue", "on_schedule"]);
  });
});
