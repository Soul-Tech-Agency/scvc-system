import { focusManager, onlineManager } from "@tanstack/react-query";
import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient, renderInCompany, restrictedTo } from "@/test/render";
import { gate } from "@/test/uploads";

import { dailyReportKeys } from "../api/keys";
import type { RoutineRun } from "../api/routine-runs";
import type { Task } from "../api/tasks";
import { ALL_VISITED } from "../lib/inspection-round";
import { AREA_ID, SECTOR_ID, aRoutineRun, aSector, aTask, concludedRun } from "../test/factories";
import { errorJson, pageMeta, serveSectors, wire } from "../test/helpers";
import { TodayPage } from "./today-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type ReportData = components["schemas"]["DailyReportData"];

const TODAY = "2026-10-17";
const DOES_THE_ROUND = ["observation:create", "observation:read"];
const NO_CONNECTION = "Sem conexão com o servidor. Confira a internet e tente de novo.";
const SHED = { id: AREA_ID, name: "Barracão" };
const VISITED: ReportData["areas"] = [
  { ...SHED, sectors: [{ id: SECTOR_ID, name: "Oficina", score: 5, points: [] }] },
];
const toVisit = (sectors: number): ReportData["not_visited"] =>
  Array.from({ length: sectors }, (_, index) => ({
    area: SHED,
    sector: { id: `s${index}`, name: `Setor ${index}` },
    last_observed_on: null,
  }));
const aReport = (report: Partial<ReportData> = {}): ReportData => ({
  date: TODAY,
  inspected_by: [],
  areas: [],
  not_visited: [],
  routines: [],
  ...report,
});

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

function serveReport(report: Partial<ReportData> = {}): string[] {
  const days: string[] = [];
  server.use(
    http.get("/daily-reports/{date}", ({ params, response }) => {
      days.push(params.date);
      return response(200).json({ data: aReport({ date: params.date, ...report }) });
    }),
  );
  return days;
}

function refuseReport(status: number) {
  server.use(
    http.get("/daily-reports/{date}", ({ response }) =>
      response.untyped(HttpResponse.json(errorJson("refused", "Erro inesperado."), { status })),
    ),
  );
}

const open = (...permissions: string[]) =>
  renderInCompany(<TodayPage />, { membership: restrictedTo(...permissions) });

const round = () => screen.findByRole("region", { name: "Vistoria de hoje" });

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
    onlineManager.setOnline(true);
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

  it("never shows yesterday's routines and tasks as today's when the day turns with the page open", async () => {
    serveToday([watered], [later]);
    open();
    expect(await screen.findByText("1 de 1 feita")).toBeInTheDocument();
    expect(await screen.findByText("Nenhuma tarefa atrasada nem para hoje.")).toBeInTheDocument();

    vi.setSystemTime(new Date("2026-10-18T10:00:00Z"));
    server.use(
      http.get("/routine-runs/mine", ({ response }) => response(500).json(errorJson("internal", "Erro inesperado."))),
      http.get("/tasks/mine", ({ response }) => response(500).json(errorJson("internal", "Erro inesperado."))),
    );
    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });
    expect(await screen.findByText("Domingo, 18/10/2026")).toBeInTheDocument();
    await waitFor(() => expect(screen.getAllByText("Erro inesperado.")).toHaveLength(2));
    expect(screen.queryByText("1 de 1 feita")).not.toBeInTheDocument();
    expect(screen.queryByText("Nenhuma tarefa atrasada nem para hoje.")).not.toBeInTheDocument();

    serveToday([fed], [dueToday]);
    for (const retry of screen.getAllByRole("button", { name: "Tentar de novo" })) await userEvent.click(retry);
    expect(await screen.findByText("0 de 1 feita")).toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "Limpar o pátio" })).toBeInTheDocument();
  });

  it("turns the day by itself with the page open, and reads both lists again", async () => {
    vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
    vi.setSystemTime(new Date("2026-10-18T02:59:30Z"));
    serveToday([watered], [dueToday]);
    open();
    await screen.findByText("1 de 1 feita");
    await screen.findByText("Vence hoje");

    const calls = serveToday([fed], [later]);
    act(() => {
      vi.advanceTimersByTime(60_000);
    });
    expect(screen.getByText("Domingo, 18/10/2026")).toBeInTheDocument();
    expect(screen.queryByText("1 de 1 feita")).not.toBeInTheDocument();
    expect(screen.queryByText(NO_CONNECTION)).not.toBeInTheDocument();
    expect(await screen.findByText("0 de 1 feita")).toBeInTheDocument();
    expect(await screen.findByText("Nenhuma tarefa atrasada nem para hoje.")).toBeInTheDocument();
    expect(calls).toEqual({ runs: 1, tasks: 1 });
  });

  it("says that there is no connection when the day turns without signal", async () => {
    serveToday([watered], [dueToday]);
    open();
    await screen.findByText("1 de 1 feita");
    await screen.findByText("Vence hoje");
    onlineManager.setOnline(false);
    vi.setSystemTime(new Date("2026-10-18T10:00:00Z"));
    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });
    expect(await screen.findAllByText(NO_CONNECTION)).toHaveLength(2);
    expect(screen.queryByText("Vence hoje")).not.toBeInTheDocument();
    expect(screen.queryByText("1 de 1 feita")).not.toBeInTheDocument();
  });
});

describe("the round on the page Hoje", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
  });

  afterEach(() => vi.useRealTimers());

  it.each<[number, ReportData["areas"], string, string]>([
    [3, VISITED, "3 setores faltam visitar.", "Fazer a vistoria"],
    [1, [], "1 setor falta visitar.", "Fazer a vistoria"],
    [0, VISITED, ALL_VISITED, "Ver a vistoria"],
  ])("tells who does the round that %i sectors are left, reading only the day's report", async (left, areas, text, link) => {
    serveToday([fed], [dueToday]);
    const days = serveReport({ areas, not_visited: toVisit(left) });
    const sectors = serveSectors([aSector()]);
    const { container } = open(...DOES_THE_ROUND);
    const block = await round();
    expect(within(block).getByText(text)).toBeInTheDocument();
    expect(links(block)).toEqual([[link, "/tarefas/vistoria"]]);
    expect([days, sectors.queries.length]).toEqual([[TODAY], 0]);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("asks whether the company has sectors only when the report names none", async () => {
    serveToday([], []);
    serveReport();
    const sectors = serveSectors([aSector()]);
    open(...DOES_THE_ROUND);
    expect(await round()).toHaveTextContent(ALL_VISITED);
    expect(sectors.queries.map(String)).toEqual(["per_page=1"]);
    expect(screen.queryByText("Nada para você hoje")).not.toBeInTheDocument();
  });

  it.each<[string[]]>([[["observation:create"]], [DOES_THE_ROUND]])(
    "isn't there in a company without sectors, for who has %j",
    async (permissions) => {
      serveToday([], []);
      serveReport();
      serveSectors([]);
      open(...permissions);
      expect(await screen.findByRole("heading", { name: "Nada para você hoje" })).toBeInTheDocument();
      expect(screen.queryByRole("region")).not.toBeInTheDocument();
    },
  );

  it("doesn't count for who can't read the observations", async () => {
    serveToday([fed], []);
    const days = serveReport({ not_visited: toVisit(2) });
    serveSectors([aSector()]);
    open("observation:create");
    const block = await round();
    expect(within(block).getByText("Registre o que viu em cada setor.")).toBeInTheDocument();
    expect(links(block)).toEqual([["Fazer a vistoria", "/tarefas/vistoria"]]);
    expect(days).toEqual([]);
  });

  it("does the same when the API refuses the day", async () => {
    serveToday([fed], []);
    refuseReport(403);
    serveSectors([aSector()]);
    open(...DOES_THE_ROUND);
    expect(within(await round()).getByText("Registre o que viu em cada setor.")).toBeInTheDocument();
    expect(screen.queryByText("Erro inesperado.")).not.toBeInTheDocument();
  });

  it("says in its own block that the day couldn't be read, still leads to the round, and tries again", async () => {
    serveToday([], []);
    refuseReport(500);
    serveSectors([aSector()]);
    open(...DOES_THE_ROUND);
    const block = await round();
    expect(within(block).getByText("Erro inesperado.")).toBeInTheDocument();
    expect(links(block)).toEqual([["Fazer a vistoria", "/tarefas/vistoria"]]);
    serveReport({ not_visited: toVisit(2) });
    await userEvent.click(within(block).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(block).findByText("2 setores faltam visitar.")).toBeInTheDocument();
  });

  it("stays hidden while nobody knows whether there are sectors, without saying that there is nothing", async () => {
    const held = gate();
    serveToday([], []);
    server.use(
      http.get("/sectors", async ({ request, response }) => {
        await held.wait;
        return response(200).json({ data: wire([aSector()]), meta: pageMeta(new URL(request.url).searchParams, 1) });
      }),
    );
    open("observation:create");
    await waitFor(() => expect(screen.queryByRole("region")).not.toBeInTheDocument());
    expect(screen.getByText("Carregando…")).toBeInTheDocument();
    expect(screen.queryByText("Nada para você hoje")).not.toBeInTheDocument();
    held.open();
    expect(await round()).toHaveTextContent("Registre o que viu em cada setor.");
  });

  it("asks nothing and shows nothing without observation:create, even with the day already read", async () => {
    serveToday([fed], []);
    const days = serveReport();
    const sectors = serveSectors([aSector()]);
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(dailyReportKeys.detail(TODAY), aReport({ not_visited: toVisit(2) }));
    renderInCompany(<TodayPage />, { membership: restrictedTo("observation:read"), queryClient });
    await screen.findByText("0 de 1 feita");
    expect(screen.queryByText("Vistoria de hoje")).not.toBeInTheDocument();
    expect([days.length, sectors.queries.length]).toEqual([0, 0]);
  });
});
