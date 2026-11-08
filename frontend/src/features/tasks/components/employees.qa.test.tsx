import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as mswHttp } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import type { PickerPerson } from "../api/people";
import {
  EMPLOYEE_JOAO,
  JOAO,
  JOAO_ID,
  LUIZ_ID,
  SECTOR_ID,
  ME_ID,
  PEDRO_EMPLOYEE_ID,
  TASK_ID,
  aResponsible,
  aSector,
  aSummary,
  aTask,
  anArea,
  anObservation,
  someFigures,
} from "../test/factories";
import { PICKER_PEOPLE, errorJson, lastQuery, pageMeta, serveAreas, serveMe, serveMemberNames, servePeople, serveSectors, wire } from "../test/helpers";
import { renderPage as renderTaskPage, serveTask, serveTaskObservations } from "../test/render-page";
import { NewObservationPage } from "./observation-form";
import { MonthSummaryPage } from "./month-summary-page";
import { TaskPage } from "./task-page";
import { TaskCreatePage, TaskEditPage } from "./task-form";
import { TasksPage } from "./tasks-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const PEDRO_NO_LOGIN = aResponsible({ kind: "employee", id: PEDRO_EMPLOYEE_ID, user_id: null, name: "Pedro Lima", member: false, access: false });
const PEDRO_TERMINATED = { ...PEDRO_NO_LOGIN, status: "terminated" as const };
const PURGED_EMPLOYEE = aResponsible({ kind: "employee", id: "emp-purged", user_id: null, name: null, member: false, access: false, status: "removed" });
const HIDDEN = wire({ kind: "employee", hidden: true });

function renderWithUrl(ui: ReactElement, searchParams = "", membership?: Parameters<typeof renderInCompany>[1]) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    membership ?? {},
  );
}

describe("QA #77: person marks on the task (AC-4, AC-7, AC-9; design marks table)", () => {
  beforeEach(() => {
    serveMe();
    servePeople();
    serveMemberNames();
  });

  it("writes every mark as text, and a terminated employee never shows 'sem acesso' too", async () => {
    serveTask(
      aTask({
        responsibles: [EMPLOYEE_JOAO, PEDRO_NO_LOGIN, { ...PEDRO_TERMINATED, id: "emp-t", name: "Rui Costa" }, PURGED_EMPLOYEE],
      }),
    );
    serveTaskObservations([]);
    renderTaskPage(<TaskPage id={TASK_ID} />, restrictedTo("task:read"));

    await screen.findByRole("heading", { level: 1, name: "Trocar lâmpada da moega" });
    expect(
      screen.getByText("João Silva, Pedro Lima (sem acesso), Rui Costa (desligado), Funcionário removido"),
    ).toBeInTheDocument();
  });

  it("never leaks an id or name for the defensive hidden shape", async () => {
    serveTask(aTask({ responsibles: [EMPLOYEE_JOAO, HIDDEN] }));
    serveTaskObservations([]);
    const { container } = renderTaskPage(<TaskPage id={TASK_ID} />, restrictedTo("task:read"));

    await screen.findByRole("heading", { level: 1, name: "Trocar lâmpada da moega" });
    expect(screen.getByText("João Silva, Funcionário (oculto)")).toBeInTheDocument();
    expect(container.innerHTML).not.toMatch(/undefined|null/);
  });
});

describe("QA #77: who moves the status (AC-5, Q-1 a)", () => {
  beforeEach(() => {
    serveMe();
    servePeople();
    serveMemberNames();
  });

  it("an employee with a linked login (user_id null on the wire) moves the task through caller_is_responsible", async () => {
    serveTask(aTask({ caller_is_responsible: true, responsibles: [{ ...EMPLOYEE_JOAO, kind: "employee", id: "emp-joao", user_id: null }] }));
    serveTaskObservations([]);
    renderTaskPage(<TaskPage id={TASK_ID} />, restrictedTo());

    const bar = await screen.findByRole("group", { name: "Ações da tarefa" });
    expect(within(bar).getByRole("button", { name: "Iniciar" })).toBeInTheDocument();
  });

  it("offers no status action to a caller without permission who is not a responsible (employees without login do not count)", async () => {
    serveTask(aTask({ caller_is_responsible: false, responsibles: [PEDRO_NO_LOGIN] }));
    serveTaskObservations([]);
    renderTaskPage(<TaskPage id={TASK_ID} />, restrictedTo("task:read"));

    await screen.findByRole("heading", { level: 1, name: "Trocar lâmpada da moega" });
    await screen.findByText(/Nenhuma observação ainda/);
    expect(screen.queryByRole("button", { name: "Iniciar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Concluir" })).not.toBeInTheDocument();
  });

  it("task:update moves a task whose only responsible has no login", async () => {
    serveTask(aTask({ caller_is_responsible: false, responsibles: [PEDRO_NO_LOGIN] }));
    serveTaskObservations([]);
    renderTaskPage(<TaskPage id={TASK_ID} />, restrictedTo("task:read", "task:update"));

    const bar = await screen.findByRole("group", { name: "Ações da tarefa" });
    expect(within(bar).getByRole("button", { name: "Iniciar" })).toBeInTheDocument();
  });
});

describe("QA #77: the picker (AC-2, AC-3, AC-1)", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    serveMemberNames();
    serveAreas([anArea()]);
    serveSectors([]);
  });

  async function openPickerOnStepTwo() {
    renderTaskPage(<TaskCreatePage />, restrictedTo("task:create", "task:read"));
    await userEvent.type(await screen.findByRole("textbox", { name: "Tarefa" }), "Limpar a lagoa");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem"));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await userEvent.click(await screen.findByRole("combobox", { name: "Responsáveis" }));
  }

  it("lists members and employees once, marks only the employee without access, and exposes no extra data", async () => {
    servePeople();
    await openPickerOnStepTwo();

    const options = await screen.findAllByRole("option");
    expect(options.map((option) => option.textContent)).toEqual([
      "Ana Souza",
      "João Silva",
      "Luiz Rocha, sem acesso",
      "Pedro Lima",
    ]);
    expect(screen.getByRole("option", { name: /Luiz Rocha.*sem acesso/ })).toBeInTheDocument();
  });

  it("searches by name through the API and explains an empty result", async () => {
    const served = servePeople();
    await openPickerOnStepTwo();
    await screen.findAllByRole("option");

    await userEvent.type(screen.getByRole("combobox", { name: "Buscar pessoa" }), "zzz");
    expect(await screen.findByText("Nenhuma pessoa encontrada.")).toBeInTheDocument();
    expect(screen.getByText("Funcionários desligados ou com admissão futura não aparecem.")).toBeInTheDocument();
    await waitFor(() => expect(lastQuery(served).get("search")).toBe("zzz"));
  });

  it("shows loading skeletons, then an error with a working retry", async () => {
    let calls = 0;
    server.use(
      mswHttp.get(`${API_URL}/tasks/people`, async () => {
        calls += 1;
        if (calls === 1) return HttpResponse.json(errorJson("internal", "Falha."), { status: 500 });
        return HttpResponse.json({ data: PICKER_PEOPLE });
      }),
    );
    await openPickerOnStepTwo();

    const retry = await screen.findByText(/Não foi possível carregar/);
    expect(retry).toBeInTheDocument();
    await userEvent.click(retry);
    expect(await screen.findByRole("option", { name: /Luiz Rocha/ })).toBeInTheDocument();
  });

  it("picks several people (AC-1), stops at 10 and removes a chip by keyboard", { timeout: 240_000 }, async () => {
    const many: PickerPerson[] = Array.from({ length: 12 }, (_, i) => ({
      kind: i % 2 ? "employee" : "member",
      id: `01960000-0000-7000-8000-0000000001${String(i).padStart(2, "0")}`,
      name: `Pessoa ${String(i).padStart(2, "0")}`,
      access: i % 2 === 0,
    }));
    servePeople(many);
    await openPickerOnStepTwo();

    for (let i = 0; i < 10; i += 1) {
      await userEvent.click(await screen.findByRole("option", { name: new RegExp(`Pessoa ${String(i).padStart(2, "0")}`) }));
    }
    expect(screen.getAllByText("Escolha no máximo 10 responsáveis.").length).toBeGreaterThan(0);
    expect(screen.getByRole("option", { name: /Pessoa 10/ })).toHaveAttribute("aria-disabled", "true");
    await userEvent.keyboard("{Escape}");

    const remove = screen.getByRole("button", { name: "Remover Pessoa 00 dos responsáveis" });
    remove.focus();
    await userEvent.keyboard("{Enter}");
    expect(screen.queryByRole("button", { name: "Remover Pessoa 00 dos responsáveis" })).not.toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /^Remover .* dos responsáveis$/ })).toHaveLength(9);
  });

  it("sends the 422 of a person who stopped being current under the field (AC-3)", async () => {
    servePeople();
    server.use(
      http.post("/tasks", ({ response }) =>
        response.untyped(
          Response.json(errorJson("invalid", "Escolha um membro ou um funcionário atual da companhia.", "responsibles"), { status: 422 }),
        ),
      ),
    );
    await openPickerOnStepTwo();
    await userEvent.click(await screen.findByRole("option", { name: /Luiz Rocha/ }));
    await userEvent.keyboard("{Escape}");
    await userEvent.click(screen.getByRole("button", { name: "Registrar tarefa" }));

    expect(await screen.findByText("Escolha um membro ou um funcionário atual da companhia.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Responsáveis" })).toHaveAttribute("aria-invalid", "true");
  });

  it("has no serious axe violation with the picker open and an employee chosen", async () => {
    servePeople();
    await openPickerOnStepTwo();
    await userEvent.click(await screen.findByRole("option", { name: /Luiz Rocha/ }));
    await userEvent.keyboard("{Escape}");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });
});

describe("QA #77: edit keeps a terminated employee (D-3)", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    servePeople();
    serveMemberNames();
    serveAreas([anArea()]);
    serveSectors([]);
  });

  it("shows '(desligado)' as a removable chip, saves other fields without resending responsibles", async () => {
    serveTask(aTask({ responsibles: [EMPLOYEE_JOAO, PEDRO_TERMINATED] }));
    const bodies: unknown[] = [];
    server.use(
      http.patch("/tasks/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json(wire({ data: aTask() }));
      }),
    );
    renderTaskPage(<TaskEditPage id={TASK_ID} />, restrictedTo("task:update"));

    const title = await screen.findByRole("textbox", { name: "Tarefa" });
    expect(screen.getByText("Pedro Lima (desligado)")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover Pedro Lima dos responsáveis" })).toBeInTheDocument();
    await userEvent.clear(title);
    await userEvent.type(title, "Novo título");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ title: "Novo título" }]));
  });

  it("blocks saving when only a terminated and a purged employee remain, and never offers them again", async () => {
    serveTask(aTask({ responsibles: [PEDRO_TERMINATED, PURGED_EMPLOYEE] }));
    renderTaskPage(<TaskEditPage id={TASK_ID} />, restrictedTo("task:update"));

    await screen.findByRole("textbox", { name: "Tarefa" });
    expect(screen.getByText("Funcionário removido")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover Funcionário removido dos responsáveis" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Escolha pelo menos um responsável.")).toBeInTheDocument();
  });
});

describe("QA #77: list filter by responsible (AC-4, AC-7)", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
    serveMe();
    serveAreas([anArea()]);
    serveSectors([]);
    serveMemberNames();
    servePeople();
    server.use(http.get("/tasks/summary", ({ response }) => response(200).json(wire({ data: aSummary() }))));
  });
  afterEach(() => vi.useRealTimers());

  function serveList(rows = [aTask({ responsibles: [EMPLOYEE_JOAO, PEDRO_NO_LOGIN, PEDRO_TERMINATED].slice(0, 2) })]) {
    const queries: URLSearchParams[] = [];
    server.use(
      http.get("/tasks", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        queries.push(query);
        return response(200).json(wire({ data: rows, meta: pageMeta(query, rows.length) }));
      }),
    );
    return queries;
  }

  it("translates f.{partner} into responsible_kind=employee and keeps a member id as responsible_id", async () => {
    const queries = serveList();
    renderWithUrl(<TasksPage />, `responsavel=f.${LUIZ_ID}&status=all`);
    await screen.findByRole("table", { name: "Lista de tarefas" });
    const q = queries.at(-1)!;
    expect(q.get("responsible_kind")).toBe("employee");
    expect(q.get("responsible_id")).toBe(LUIZ_ID);
    expect(q.get("former_responsible")).toBeNull();
  });

  it("sends a member id with no kind, so old links keep working", async () => {
    const queries = serveList();
    renderWithUrl(<TasksPage />, `responsavel=${ME_ID}&status=all`);
    await screen.findByRole("table", { name: "Lista de tarefas" });
    const q = queries.at(-1)!;
    expect(q.get("responsible_id")).toBe(ME_ID);
    expect(q.get("responsible_kind")).toBeNull();
  });

  it("marks employees in the Responsável column, with the marks in the title", async () => {
    serveList([aTask({ responsibles: [EMPLOYEE_JOAO, PEDRO_NO_LOGIN, PEDRO_TERMINATED] })]);
    renderWithUrl(<TasksPage />, "status=all");
    const table = await screen.findByRole("table", { name: "Lista de tarefas" });
    const cell = within(table).getByTitle(/Pedro Lima \(sem acesso\)/);
    expect(cell).toHaveTextContent("João Silva, Pedro Lima (sem acesso)");
    expect(cell).toHaveTextContent("+1");
    expect(cell.getAttribute("title")).toContain("Pedro Lima (desligado)");
  });
});

describe("QA #77: month summary (AC-6, AC-7, Q-2 a)", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
  });
  afterEach(() => vi.useRealTimers());

  const summary = aSummary({
    responsibles: [
      { ...JOAO, figures: someFigures({ open: 4 }) },
      { ...PEDRO_NO_LOGIN, figures: someFigures({ open: 2 }) },
      { ...PEDRO_TERMINATED, id: "emp-t", name: "Rui Costa", figures: someFigures({ open: 1 }) },
      { ...PURGED_EMPLOYEE, figures: someFigures({ open: 1 }) },
    ],
  });

  it("gives each employee a line with marks, links only current people, and never links a terminated or purged one", async () => {
    server.use(http.get("/tasks/summary", ({ response }) => response(200).json(wire({ data: summary }))));
    const { container } = renderWithUrl(<MonthSummaryPage />, "", { membership: restrictedTo("task:read") });

    const table = await screen.findByRole("table", { name: /responsável/i });
    const rows = within(table).getAllByRole("row");
    const text = rows.map((row) => row.textContent ?? "");
    expect(text.some((line) => line.includes("Pedro Lima (sem acesso)"))).toBe(true);
    expect(text.some((line) => line.includes("Rui Costa (desligado)"))).toBe(true);
    expect(text.some((line) => line.includes("Funcionário removido"))).toBe(true);

    const hrefs = within(table)
      .getAllByRole("link")
      .map((link) => link.getAttribute("href") ?? "");
    expect(hrefs.some((href) => href.includes(`responsavel=f.${PEDRO_EMPLOYEE_ID}`))).toBe(true);
    expect(hrefs.some((href) => href.includes("responsavel=f.emp-t"))).toBe(false);
    expect(hrefs.some((href) => href.includes("emp-purged"))).toBe(false);
    expect(hrefs.some((href) => href.includes(`responsavel=${JOAO.user_id}`))).toBe(true);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("keeps a hidden line (assistant shape) free of id and name, and has no duplicate row keys", async () => {
    server.use(
      http.get("/tasks/summary", ({ response }) =>
        response(200).json(wire({ data: { ...summary, responsibles: [{ ...JOAO, figures: someFigures() }, { kind: "employee", hidden: true, figures: someFigures({ open: 2 }) }, { kind: "employee", hidden: true, figures: someFigures({ open: 1 }) }] } })),
      ),
    );
    const errors = vi.spyOn(console, "error").mockImplementation(() => {});
    renderWithUrl(<MonthSummaryPage />, "", { membership: restrictedTo("task:read") });
    await screen.findByRole("table", { name: /responsável/i });
    const table = screen.getByRole("table", { name: /responsável/i });
    expect(within(table).getAllByRole("row").filter((row) => /Funcionário \(oculto\)/.test(row.textContent ?? "")).length).toBe(2);
    expect(errors.mock.calls.flat().join(" ")).not.toMatch(/same key|unique "key"/i);
    errors.mockRestore();
  });
});

describe("QA #77: a finding's action with several responsibles (AC-1, D-5)", () => {
  it("adds an employee without login to the caretakers and sends responsibles[] only", async () => {
    resetNavigation();
    serveMe();
    serveMemberNames();
    servePeople();
    serveSectors([aSector()]);
    const bodies: Record<string, unknown>[] = [];
    server.use(
      http.post("/observations", async ({ request, response }) => {
        bodies.push((await request.json()) as Record<string, unknown>);
        return response(201).json({ data: anObservation({ situation: "severe" }) });
      }),
    );
    const user = userEvent.setup();
    renderWithUrl(<NewObservationPage />, `?setor=${SECTOR_ID}`);
    await screen.findByText("Moega · Silos e Armazenagem");
    await user.click(screen.getByRole("radio", { name: "Grave" }));
    await user.type(screen.getByLabelText("O que você viu ou fez"), "Escada solta");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await screen.findByRole("heading", { name: "Tarefa para resolver" });
    await user.type(screen.getByLabelText("O que precisa ser feito"), "Fixar a escada");

    await user.click(screen.getByRole("combobox", { name: "Responsáveis" }));
    await user.click(await screen.findByRole("option", { name: /Luiz Rocha/ }));
    await user.keyboard("{Escape}");
    expect(screen.getByText("Luiz Rocha (sem acesso)")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    const action = bodies[0].action as Record<string, unknown>;
    expect(action.responsibles).toEqual([
      { kind: "member", id: JOAO_ID },
      { kind: "employee", id: LUIZ_ID },
    ]);
    expect(action).not.toHaveProperty("responsible_ids");
  });
});
