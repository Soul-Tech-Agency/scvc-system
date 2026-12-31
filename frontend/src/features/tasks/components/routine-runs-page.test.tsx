import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import type { RoutineRun } from "../api/routine-runs";
import { JOAO_ID, LUIZ_ID, ROUTINE_ID, RUN_ID, aRoutine, aRoutineRun, concludedRun } from "../test/factories";
import { errorJson, lastQuery, pageMeta, serveMe, servePeople, serveRoutines, wire, type Served } from "../test/helpers";
import { RoutineRunsPage } from "./routine-runs-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const MARIA = { user_id: JOAO_ID, name: "Maria", member: true };
const PENDING = aRoutineRun();
const DONE = concludedRun(aRoutineRun({ id: "r2", routine_id: "rt2", title: "Limpar a moega" }), ["item-racao"], {
  concluded_by: MARIA,
});
const NOT_DONE = aRoutineRun({ id: "r3", day: "2026-10-16", not_done: true });
const LATE = concludedRun(
  aRoutineRun({ id: "r4", day: "2026-10-16", title: "Limpar o pátio" }),
  ["item-racao", "item-agua", "item-ovos"],
  { late: true, concluded_by: MARIA },
);

function serveRuns(rows: RoutineRun[]): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/routine-runs", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: wire(rows), meta: pageMeta(query, rows.length) });
    }),
  );
  return served;
}

function open(searchParams = "", membership: ActiveCompany["membership"] = restrictedTo("routine:read")) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      <RoutineRunsPage />
    </NuqsTestingAdapter>,
    { membership },
  );
}

const table = () => screen.findByRole("table", { name: "Lista de execuções das rotinas" });

const cells = (row: HTMLElement) =>
  within(row)
    .getAllByRole("cell")
    .map((cell) => cell.textContent);

beforeEach(() => {
  resetNavigation();
  setLocation("/tarefas/execucoes");
  setViewportWidth(1280);
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
  serveMe();
  servePeople([
    { kind: "member", id: JOAO_ID, name: "João", access: true },
    { kind: "employee", id: LUIZ_ID, name: "José", access: false },
  ]);
  serveRoutines([aRoutine()]);
});

afterEach(() => vi.useRealTimers());

describe("RoutineRunsPage", () => {
  it("shows the last 7 days: what was done, when, by whom, and what was left unmarked (AC-25, AC-27)", async () => {
    const served = serveRuns([PENDING, DONE, NOT_DONE, LATE]);
    open();

    const [, ...rows] = within(await table()).getAllByRole("row");
    expect(rows.map(cells)).toEqual([
      ["17/10/2026", "Tratar as galinhas", "João", "Pendente", "—", "—"],
      ["17/10/2026", "Limpar a moega", "João", "Feita", "2 (Água, Ovos)", "Maria"],
      ["16/10/2026", "Tratar as galinhas", "João", "Não feita", "—", "—"],
      ["16/10/2026", "Limpar o pátio", "João", "Feita em 17/10/2026 (atrasada)", "Nenhum", "Maria"],
    ]);
    expect(within(rows[0]).getByRole("link", { name: "Execução de 17/10/2026: Tratar as galinhas" })).toHaveAttribute(
      "href",
      `/tarefas/execucoes/${RUN_ID}`,
    );
    expect(screen.getByRole("heading", { level: 1, name: "Execuções" })).toBeInTheDocument();
    expect(screen.getByText("4 execuções nos últimos 7 dias")).toBeInTheDocument();
    expect(Object.fromEntries(lastQuery(served))).toEqual({
      page: "1",
      per_page: "20",
      from: "2026-10-11",
      to: "2026-10-17",
    });
    const pages = within(screen.getByRole("navigation", { name: "Páginas de rotinas" }));
    expect(pages.getByRole("link", { name: "Execuções" })).toHaveAttribute("aria-current", "page");
    expect(pages.getByRole("link", { name: "Rotinas" })).toHaveAttribute("href", "/tarefas/rotinas");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows the same on a phone, with 44 px to touch", async () => {
    setViewportWidth(320);
    serveRuns([DONE, PENDING]);
    const { container } = open("?situacao=done");

    const link = await screen.findByRole("link", { name: "17/10/2026 · Limpar a moega" });
    expect(link).toHaveClass("min-h-11");
    expect(link).toHaveAttribute("href", "/tarefas/execucoes/r2");
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.getByText("Itens sem marcar: 2 (Água, Ovos)")).toBeInTheDocument();
    expect(screen.getAllByText(/^Feita por/).map((line) => line.textContent)).toEqual(["Feita por Maria"]);
    expect(screen.getByRole("button", { name: "Situação: Feita (remover filtro)" })).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("turns the filters of the link into the API's, and names them", async () => {
    const served = serveRuns([NOT_DONE]);
    open(`?periodo=todos&rotina=${ROUTINE_ID}&situacao=not_done&responsavel=f.${LUIZ_ID}`);
    await table();

    expect(Object.fromEntries(lastQuery(served))).toEqual({
      page: "1",
      per_page: "20",
      routine_id: ROUTINE_ID,
      status: "not_done",
      responsible_kind: "employee",
      responsible_id: LUIZ_ID,
    });
    expect(screen.getByRole("button", { name: "Dia: Todo o período" })).toBeInTheDocument();
    expect(screen.getAllByText("1 execução").length).toBeGreaterThan(0);
    for (const name of ["Rotina: Tratar as galinhas", "Situação: Não feita", "Responsável: José"]) {
      expect(await screen.findByRole("combobox", { name })).toBeInTheDocument();
    }
  });

  it("offers the removed routines too, because their runs are still there", async () => {
    const routines = serveRoutines([
      aRoutine(),
      aRoutine({ id: "rt9", title: "Varrer o galpão", deleted_at: "2026-10-10T12:00:00Z" }),
    ]);
    const served = serveRuns([PENDING]);
    open();
    await table();
    await waitFor(() =>
      expect(Object.fromEntries(lastQuery(routines))).toEqual({ per_page: "100", include_removed: "true" }),
    );

    await userEvent.click(screen.getByRole("combobox", { name: "Rotina: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Varrer o galpão (removida)" }));
    await waitFor(() => expect(lastQuery(served).get("routine_id")).toBe("rt9"));
    expect(screen.getByRole("combobox", { name: "Rotina: Varrer o galpão (removida)" })).toBeInTheDocument();
  });

  it("names a routine that is not in the list by its run, and never says Todas while it filters by one", async () => {
    serveRoutines([]);
    serveRuns([PENDING]);
    const first = open(`?rotina=${ROUTINE_ID}`);
    expect(await screen.findByRole("combobox", { name: "Rotina: Tratar as galinhas" })).toBeInTheDocument();
    first.unmount();

    serveRuns([]);
    open(`?rotina=${ROUTINE_ID}`);
    expect(await screen.findByRole("combobox", { name: "Rotina: não encontrado" })).toBeInTheDocument();
  });

  it("explains a period without runs, and tells it from filters that match nothing", async () => {
    const served = serveRuns([]);
    const empty = open();
    expect(await screen.findByText("Nenhuma execução neste período")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver as rotinas" })).toHaveAttribute("href", "/tarefas/rotinas");
    empty.unmount();

    open("?situacao=done&periodo=30d");
    expect(
      await screen.findByText(
        "Nenhuma execução corresponde aos filtros. Só aparecem os dias escolhidos em Dia. Confira o que você escolheu ou limpe os filtros.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);
    expect(await screen.findByText("Nenhuma execução neste período")).toBeInTheDocument();
    await waitFor(() => expect(lastQuery(served).get("from")).toBe("2026-10-11"));
    expect(lastQuery(served).has("status")).toBe(false);
  });

  it("shows the API's message with a retry when loading fails", async () => {
    server.use(
      http.get("/routine-runs", ({ response }) => response(500).json(errorJson("internal", "Erro interno. Tente novamente."))),
    );
    open();
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    serveRuns([PENDING]);
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await table()).toBeInTheDocument();
  });

  it("is forbidden without routine:read, also when the API says so", async () => {
    const member = open("", restrictedTo("routine:update"));
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    member.unmount();

    server.use(
      http.get("/routine-runs", ({ response }) => response(403).json(errorJson("forbidden", "Você não tem permissão."))),
    );
    open();
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});
