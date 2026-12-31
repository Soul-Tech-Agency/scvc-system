import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import type { Task } from "../api/tasks";
import { AREA_ID, JOAO, JOAO_ID, SECTOR_ID, aPerson, aSector, aSummary, aTask, anArea, someFigures } from "../test/factories";
import { errorJson, lastQuery, pageMeta, serveAreas, serveMe, serveMemberNames, servePeople, serveSectors, type Served, wire } from "../test/helpers";
import { TasksPage } from "./tasks-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });


function serveTasks(pick: (query: URLSearchParams) => Task[], total?: number): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/tasks", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const rows = pick(query);
      return response(200).json(wire({ data: rows, meta: pageMeta(query, total ?? rows.length) }));
    }),
  );
  return served;
}

function serveSummary(summary = aSummary()) {
  server.use(http.get("/tasks/summary", ({ response }) => response(200).json(wire({ data: summary }))));
}

function renderPage(
  ui: ReactElement,
  {
    membership,
    searchParams = "",
    onUrlUpdate,
  }: { membership?: ActiveCompany["membership"]; searchParams?: string; onUrlUpdate?: OnUrlUpdateFunction } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

const late = aTask({ situation: "overdue", days_late: 2, deadline: "2026-10-15" });
const today = aTask({
  id: "t2",
  number: 11,
  title: "Limpar o pátio",
  responsibles: [JOAO, aPerson({ user_id: "u9", name: "Maria", member: false, status: "removed" }), aPerson({ user_id: "u8", name: "Rui" })],
  priority: "medium",
  deadline: null,
  situation: null,
  status: "in_progress",
});

describe("TasksPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
    serveMe();
    serveAreas([anArea()]);
    serveSectors([]);
    serveMemberNames();
    servePeople();
    serveSummary();
  });

  afterEach(() => vi.useRealTimers());

  it("lists the open tasks with their situation, responsibles, and the attention strip", async () => {
    const served = serveTasks(() => [late, today], 42);
    renderPage(<TasksPage />);

    const table = await screen.findByRole("table", { name: "Lista de tarefas" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "Trocar lâmpada da moega" })).toHaveAttribute(
      "href",
      "/tarefas/01960000-0000-7000-8000-00000000c001",
    );
    expect(within(rows[1]).getByRole("link", { name: "12" })).toHaveAttribute("href", "/tarefas/01960000-0000-7000-8000-00000000c001");
    expect(rows[1]).toHaveTextContent("Atrasada · 2 dias");
    expect(rows[1]).toHaveTextContent("João Silva, Pedro Lima");
    expect(rows[1]).toHaveTextContent("15/10/2026");
    expect(rows[1]).toHaveTextContent("Alta");
    expect(rows[2]).toHaveTextContent("João Silva, Maria (não é mais membro) +1");
    expect(rows[2]).toHaveTextContent("sem prazo");
    expect(rows[2]).toHaveTextContent("Em andamento");
    expect(screen.getByText("42 tarefas")).toBeInTheDocument();
    expect(lastQuery(served).getAll("status")).toEqual(["to_do", "in_progress"]);

    const strip = screen.getByRole("status", { name: "" });
    expect(within(strip).getByText("3 tarefas atrasadas")).toBeInTheDocument();
    expect(within(strip).getByText("1 tarefa vence hoje")).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Páginas de tarefas" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("filters by the strip's button", async () => {
    const served = serveTasks(() => [late]);
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    renderPage(<TasksPage />, { onUrlUpdate });
    await screen.findByRole("table", { name: "Lista de tarefas" });

    await userEvent.click(screen.getByRole("button", { name: "Ver atrasadas" }));

    await waitFor(() => expect(lastQuery(served).get("situation")).toBe("overdue"));
    expect(lastQuery(served).getAll("status")).toEqual(["to_do", "in_progress"]);
    expect(onUrlUpdate.mock.calls.at(-1)?.[0].queryString).toContain("situacao=overdue");
    expect(screen.queryByText("3 tarefas atrasadas")).not.toBeInTheDocument();
  });

  it("sends an employee filter as responsible_kind and names a non-current one in the chip", async () => {
    const served = serveTasks(() => [late]);
    renderPage(<TasksPage />, { searchParams: "responsavel=f.01960000-0000-7000-8000-0000000000aa" });
    await screen.findByRole("table", { name: "Lista de tarefas" });

    const query = lastQuery(served);
    expect(query.get("responsible_kind")).toBe("employee");
    expect(query.get("responsible_id")).toBe("01960000-0000-7000-8000-0000000000aa");
    expect(query.get("former_responsible")).toBeNull();
    expect(await screen.findByText(/Responsável: Funcionário \(desligado\)/)).toBeInTheDocument();
  });

  it("sends the URL's filters to the API", async () => {
    const served = serveTasks(() => [late]);
    renderPage(<TasksPage />, {
      searchParams:
        "status=all&area=a1&setor=s1&responsavel=ex&pediu=u1&prioridade=high&situacao=late&busca=12&periodo=personalizado&de=2026-10-01&ate=2026-10-31",
    });
    await screen.findByRole("table", { name: "Lista de tarefas" });

    const query = lastQuery(served);
    expect(query.getAll("status")).toEqual([]);
    expect(query.get("former_responsible")).toBe("true");
    expect(query.get("responsible_id")).toBeNull();
    expect(query.get("area_id")).toBe("a1");
    expect(query.get("sector_id")).toBe("s1");
    expect(query.get("requester_id")).toBe("u1");
    expect(query.get("priority")).toBe("high");
    expect(query.get("situation")).toBe("late");
    expect(query.get("search")).toBe("12");
    expect(query.get("from")).toBe("2026-10-01");
    expect(query.get("to")).toBe("2026-10-31");
    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    expect(screen.getByRole("checkbox", { name: "Só de quem saiu da companhia" })).toBeChecked();
  });

  it("lists the tasks without an area and filters by Sem área", async () => {
    const served = serveTasks(() => [aTask({ area: null })]);
    renderPage(<TasksPage />, { searchParams: `area=${AREA_ID}` });
    const table = await screen.findByRole("table", { name: "Lista de tarefas" });
    expect(within(table).getAllByRole("row")[1]).toHaveTextContent("Sem área");

    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(await screen.findByRole("combobox", { name: "Área: Silos e Armazenagem" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sem área" }));

    await waitFor(() => expect(lastQuery(served).get("without_area")).toBe("true"));
    expect(lastQuery(served).get("area_id")).toBeNull();
    expect(await screen.findByRole("combobox", { name: "Setor: Todos" })).toBeDisabled();
    expect(await screen.findByRole("button", { name: "Área: Sem área (remover filtro)" })).toBeInTheDocument();
  });

  it("shows a readable chip for each hidden filter and removes it from the URL", async () => {
    serveSectors([aSector()]);
    serveTasks(() => [late]);
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    renderPage(<TasksPage />, {
      onUrlUpdate,
      searchParams: `area=${AREA_ID}&setor=${SECTOR_ID}&prioridade=high&pediu=${JOAO_ID}&responsavel=ex`,
    });
    await screen.findByRole("table", { name: "Lista de tarefas" });

    const list = await screen.findByRole("list", { name: "Filtros aplicados" });
    expect(await within(list).findByRole("button", { name: "Área: Silos e Armazenagem (remover filtro)" })).toBeInTheDocument();
    expect(await within(list).findByRole("button", { name: "Setor: Moega (remover filtro)" })).toBeInTheDocument();
    expect(within(list).getByRole("button", { name: "Prioridade: Alta (remover filtro)" })).toBeInTheDocument();
    expect(await within(list).findByRole("button", { name: "Quem pediu: João Silva (remover filtro)" })).toBeInTheDocument();
    expect(within(list).getByRole("button", { name: "Responsável: Quem saiu da companhia (remover filtro)" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Mais filtros 5 filtros ativos" })).toBeInTheDocument();

    await userEvent.click(within(list).getByRole("button", { name: "Prioridade: Alta (remover filtro)" }));

    await waitFor(() => expect(onUrlUpdate.mock.calls.at(-1)?.[0].queryString).not.toContain("prioridade"));
  });

  it("keeps Criada em in the sheet draft on a phone: closing without Aplicar sends no new request", async () => {
    setViewportWidth(360);
    const served = serveTasks(() => [late]);
    renderPage(<TasksPage />);
    await screen.findByText(late.title);
    await userEvent.click(screen.getByRole("button", { name: /^Filtros/ }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    const before = served.queries.length;
    await userEvent.click(within(sheet).getByRole("button", { name: /^Criada em/ }));
    await userEvent.click(await screen.findByRole("radio", { name: "Hoje" }));
    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Filtros" })).not.toBeInTheDocument());
    expect(served.queries.length).toBe(before);
  });

  it("says when the company has no task at all", async () => {
    serveTasks(() => []);
    renderPage(<TasksPage />);
    expect(await screen.findByRole("heading", { name: "Nenhuma tarefa cadastrada" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Registrar tarefa" })).toHaveAttribute("href", "/tarefas/nova");
    expect(screen.getByText(/Cada pessoa vê as suas tarefas no celular\./)).toBeInTheDocument();
  });

  it("says when no task is open, and shows them all", async () => {
    const served = serveTasks((query) => (query.getAll("status").length > 0 ? [] : [aTask({ status: "done", situation: "on_time" })]));
    renderPage(<TasksPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ver todas" }));
    await waitFor(() => expect(lastQuery(served).getAll("status")).toEqual([]));
    expect(await screen.findByText("No prazo")).toBeInTheDocument();
  });

  it("says when the filters find nothing, and clears them", async () => {
    const served = serveTasks(() => []);
    renderPage(<TasksPage />, { searchParams: "prioridade=low" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);
    await waitFor(() => expect(lastQuery(served).get("priority")).toBeNull());
  });

  it("shows the API's error with a retry", async () => {
    server.use(http.get("/tasks", ({ response }) => response(500).json(errorJson("internal", "Erro interno. Tente novamente."))));
    renderPage(<TasksPage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("shows no permission without task:read or on a 403", async () => {
    const { unmount } = renderPage(<TasksPage />, { membership: restrictedTo() });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    unmount();

    server.use(http.get("/tasks", ({ response }) => response(403).json(errorJson("forbidden", "Sem permissão."))));
    renderPage(<TasksPage />);
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("gives the responsible start and conclude, and the manager the rest", async () => {
    serveMe(JOAO_ID);
    serveTasks(() => [{ ...late, caller_is_responsible: true }]);
    const { unmount } = renderPage(<TasksPage />, { membership: restrictedTo("task:read") });
    await userEvent.click(await screen.findByRole("button", { name: "Ações da tarefa nº 12" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Iniciar" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Concluir" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Registrar observação" })).toHaveAttribute(
      "href",
      "/tarefas/observacoes/nova?tarefa=01960000-0000-7000-8000-00000000c001",
    );
    expect(within(menu).queryByRole("menuitem", { name: "Editar" })).not.toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Cancelar tarefa" })).not.toBeInTheDocument();
    unmount();

    serveMe();
    serveTasks(() => [aTask({ responsibles: [aPerson({ user_id: "other" })] }), aTask({ id: "t3", number: 3, status: "done", situation: "on_time" })]);
    renderPage(<TasksPage />, { membership: restrictedTo("task:read", "task:update", "change_record:read") });
    await userEvent.click(await screen.findByRole("button", { name: "Ações da tarefa nº 3" }));
    const done = await screen.findByRole("menu");
    expect(within(done).getByRole("menuitem", { name: "Reabrir" })).toBeInTheDocument();
    expect(within(done).getByRole("menuitem", { name: "Ver histórico" })).toHaveAttribute(
      "href",
      "/auditoria/alteracoes?entidade=task&registro=t3",
    );
    expect(within(done).queryByRole("menuitem", { name: "Concluir" })).not.toBeInTheDocument();
  });

  it("starts a task from the menu", async () => {
    serveTasks(() => [late]);
    let body: unknown = null;
    server.use(
      http.post("/tasks/{id}/status", async ({ request, response }) => {
        body = await request.json();
        return response(200).json(wire({ data: { ...late, status: "in_progress" } }));
      }),
    );
    renderPage(<TasksPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da tarefa nº 12" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Iniciar" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Iniciar" }));
    await waitFor(() => expect(body).toEqual({ status: "in_progress" }));
    expect(await screen.findByText("Tarefa 12 iniciada.")).toBeInTheDocument();
  });

  it("hides the strip when nothing is late", async () => {
    serveSummary(aSummary({ total: someFigures({ overdue: 0, due_today: 0 }) }));
    serveTasks(() => [late]);
    renderPage(<TasksPage />);
    await screen.findByRole("table", { name: "Lista de tarefas" });
    expect(screen.queryByText("Tarefas que precisam de você")).not.toBeInTheDocument();
  });
});
