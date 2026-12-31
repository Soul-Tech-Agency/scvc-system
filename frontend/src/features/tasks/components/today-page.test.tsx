import { focusManager } from "@tanstack/react-query";
import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import type { RoutineRun } from "../api/routine-runs";
import type { Task } from "../api/tasks";
import { SECTOR_ID, aRoutineRun, aTask, concludedRun } from "../test/factories";
import { errorJson, pageMeta, wire } from "../test/helpers";
import { TodayPage } from "./today-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const watered = concludedRun(aRoutineRun({ id: "r1", title: "Dar água aos bezerros" }), []);
const swept = aRoutineRun({ id: "r2", title: "Limpar a moega", sector: { id: SECTOR_ID, name: "Moega" }, items: [] });
const fed = aRoutineRun({ id: "r3" });
const late = aTask({ id: "t1", number: 1, situation: "overdue", days_late: 2, deadline: "2026-10-15" });
const dueToday = aTask({ id: "t7", number: 7, title: "Limpar o pátio", situation: "due_today", deadline: "2026-10-17" });
const later = aTask({ id: "t3", number: 3, title: "Pintar a cerca", deadline: "2026-10-25" });

function serveToday(runs: RoutineRun[], tasks: Task[]) {
  const calls = { runs: 0, tasks: 0 };
  server.use(
    http.get("/routine-runs/mine", ({ request, response }) => {
      calls.runs += 1;
      return response(200).json(wire({ data: runs, meta: pageMeta(new URL(request.url).searchParams, runs.length) }));
    }),
    http.get("/tasks/mine", ({ request, response }) => {
      calls.tasks += 1;
      return response(200).json(wire({ data: tasks, meta: pageMeta(new URL(request.url).searchParams, tasks.length) }));
    }),
  );
  return calls;
}

const open = () => renderInCompany(<TodayPage />, { membership: restrictedTo() });

const links = (block: HTMLElement) =>
  within(block)
    .getAllByRole("link")
    .map((link) => [link.textContent, link.getAttribute("href")]);

describe("TodayPage", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
  });

  afterEach(() => {
    focusManager.setFocused(undefined);
    vi.useRealTimers();
  });

  it("shows today's routines, what is left first, and only the tasks late or due today (AC-25, AC-9)", async () => {
    serveToday([watered, swept, fed], [late, dueToday, later]);
    const { container } = open();

    expect(screen.getByRole("heading", { level: 1, name: "Hoje" })).toBeInTheDocument();
    expect(screen.getByText("Sábado, 17/10/2026")).toBeInTheDocument();
    expect(await screen.findByText("1 de 3 feitas")).toBeInTheDocument();
    const routines = screen.getByRole("region", { name: "Rotinas de hoje" });
    expect(links(routines)).toEqual([
      ["Limpar a moega", "/tarefas/execucoes/r2"],
      ["Tratar as galinhas", "/tarefas/execucoes/r3"],
      ["Dar água aos bezerros", "/tarefas/execucoes/r1"],
    ]);
    expect(within(routines).getByText("Moega · sem itens")).toBeInTheDocument();
    expect(within(routines).getAllByText("Silos e Armazenagem · 3 itens")).toHaveLength(2);
    expect(within(routines).getAllByText("Pendente")).toHaveLength(2);
    expect(within(routines).getByText("Feita")).toBeInTheDocument();

    const tasks = await screen.findByRole("region", { name: "Tarefas para hoje (2)" });
    expect(links(tasks)).toEqual([
      ["Trocar lâmpada da moega", "/tarefas/t1"],
      ["Limpar o pátio", "/tarefas/t7"],
      ["Ver todas as minhas tarefas (3)", "/tarefas/minhas"],
    ]);
    expect(within(tasks).getByText("nº 1 · Silos e Armazenagem")).toBeInTheDocument();
    expect(within(tasks).getByText("Atrasada · 2 dias")).toBeInTheDocument();
    expect(within(tasks).getByText("Vence hoje")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("lists five tasks at most, and says how many there are", async () => {
    serveToday(
      [],
      Array.from({ length: 6 }, (_, index) => ({ ...late, id: `t${index}`, title: `Tarefa ${index}` })),
    );
    open();
    const tasks = await screen.findByRole("region", { name: "Tarefas para hoje (6)" });
    expect(within(tasks).getAllByRole("listitem")).toHaveLength(5);
    await waitFor(() => expect(screen.queryByRole("region", { name: "Rotinas de hoje" })).not.toBeInTheDocument());
  });

  it("says when no open task is for today", async () => {
    serveToday([fed], [later]);
    open();
    expect(await screen.findByText("Nenhuma tarefa atrasada nem para hoje.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver todas as minhas tarefas (1)" })).toBeInTheDocument();
    expect(await screen.findByText("0 de 1 feita")).toBeInTheDocument();
  });

  it("says when there is nothing for the person", async () => {
    serveToday([], []);
    open();
    expect(await screen.findByRole("heading", { name: "Nada para você hoje" })).toBeInTheDocument();
    expect(screen.queryByRole("region")).not.toBeInTheDocument();
  });

  it("keeps one block when the other fails, and tries only that one again", async () => {
    serveToday([fed], [dueToday]);
    server.use(http.get("/routine-runs/mine", ({ response }) => response(500).json(errorJson("internal", "Erro inesperado."))));
    open();
    const routines = screen.getByRole("region", { name: "Rotinas de hoje" });
    const retry = await within(routines).findByRole("button", { name: "Tentar de novo" });
    expect(await screen.findByRole("link", { name: "Limpar o pátio" })).toBeInTheDocument();

    const calls = serveToday([fed], [dueToday]);
    await userEvent.click(retry);
    expect(await within(routines).findByRole("link", { name: "Tratar as galinhas" })).toBeInTheDocument();
    expect(calls).toEqual({ runs: 1, tasks: 0 });
  });

  it("reads again when the person comes back to the tab", async () => {
    const calls = serveToday([fed], [dueToday]);
    open();
    await screen.findByRole("link", { name: "Tratar as galinhas" });
    await screen.findByRole("link", { name: "Limpar o pátio" });
    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });
    await waitFor(() => expect(calls).toEqual({ runs: 2, tasks: 2 }));
  });
});
