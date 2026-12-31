import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  EMPLOYEE_ID,
  OCTOBER_ABSENCES,
  OCT_16_PAIRS,
  aClosing,
  aComparedSheet,
  aDay,
  aSheet,
  anEmployee,
} from "../test/factories";
import { NOT_FOUND, jsonOf, renderPage, serveOwnEmployee, servePunches, serveSheet } from "../test/helpers";
import { EmployeeTimeSheetPage } from "./employee-time-sheet-page";
import { MyTimePage } from "./my-time-page";
import { TimeSheetPrintPage } from "./time-sheet-print-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Sheet = components["schemas"]["TimeSheetData"];

const NOVEMBER = "2026-11-04T13:00:00Z";
const COUNTS = "1 feriado, 1 folga, 12 dias de férias, 1 falta justificada, 1 dia sem marcação";
const NOTE =
  "A diferença é só a conta entre o previsto e o trabalhado. Não é hora extra nem banco de horas, e não muda nenhum pagamento.";
const CLOSED_LINE = "Mês fechado. Para ajustar, o dono precisa reabrir o mês.";
const CONFLICT = "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.";
const MONTH_CLOSED = "Este mês já foi fechado. Para ajustar, o dono precisa reabrir o mês.";
const MANAGER = ["time_punch:read", "time_punch:update"] as const;

const TODAY = "2026-10-16T21:00:00Z";
const SO_FAR = aComparedSheet({
  days: aComparedSheet().days.map((day) => {
    if (day.date < "2026-10-16") return day;
    const open = { ...day, difference_minutes: null };
    return day.date === "2026-10-16" ? open : { ...open, pairs: [], minutes: 0 };
  }),
  totals: {
    until: "2026-10-15",
    hours: { expected_minutes: 5_280, worked_minutes: 4_620, difference_minutes: -660, from: "2026-10-01" },
    situations: [
      { situation: "holiday", days: 1 },
      { situation: "justified_absence", days: 1 },
      { situation: "missing", days: 1 },
    ],
  },
});

const VACATION_DAYS = Array.from({ length: 12 }, (_, index) =>
  aDay(`2026-10-${19 + index}`, [], { situation: "vacation", absence_id: "absence-3" }),
);
const ONLY_VACATION = aSheet({
  days: [aDay("2026-10-16", OCT_16_PAIRS), ...VACATION_DAYS],
  absences: [OCTOBER_ABSENCES[2]],
  totals: { until: "2026-10-31", hours: null, situations: [{ situation: "vacation", days: 12 }] },
});

const cellsOf = (row: HTMLElement) => within(row).getAllByRole("cell").map((cell) => cell.textContent);
const headersOf = (table: HTMLElement) => within(table).getAllByRole("columnheader").map((header) => header.textContent);

async function openSheet(permissions: readonly string[] = MANAGER) {
  renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, {
    searchParams: "?mes=2026-10",
    membership: restrictedTo(...permissions),
  });
  const table = await screen.findByRole("table", { name: "Ponto de outubro de 2026" });
  const user = userEvent.setup();
  const openDay = (day: string) => user.click(within(table).getByRole("button", { name: `Ações do dia ${day}` }));
  return { table, user, openDay, row: (day: string) => within(table).getByRole("row", { name: new RegExp(`^${day}`) }) };
}

const itemNames = () => screen.getAllByRole("menuitem").map((item) => item.textContent);

async function closeMenu() {
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
}

beforeEach(() => {
  resetNavigation();
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(NOVEMBER));
  vi.spyOn(notify, "success");
  vi.spyOn(notify, "info");
});
afterEach(() => vi.useRealTimers());

describe("the month's sheet", () => {
  it("shows what each day expected, the difference, and its word, with the totals and what they are not", async () => {
    serveSheet(aComparedSheet(), NOVEMBER);
    const { table, row } = await openSheet();

    expect(headersOf(table)).toEqual(["Dia", "Marcações", "Previsto", "Trabalhado", "Diferença", "Situação", "Ações"]);
    expect(cellsOf(row("12 seg"))).toEqual(["12 seg", "08:00 → 13:00", "0h00", "5h00", "+5h005 horas a mais", "Feriado", ""]);
    expect(cellsOf(row("13 ter"))).toEqual(["13 ter", "Sem marcação", "8h00", "0h00", "−8h008 horas a menos", "Sem marcação", ""]);
    expect(cellsOf(row("14 qua"))).toEqual([
      "14 qua",
      "—sem marcação",
      "8h00",
      "0h00",
      "−8h008 horas a menos",
      "Falta justificada",
      "",
    ]);
    expect(row("16 sex")).toHaveTextContent("8h04+0h044 minutos a mais");
    expect(cellsOf(row("17 sáb"))).toEqual(["17 sáb", "—sem marcação", "0h00", "0h00", "0h00nenhuma", "Folga", ""]);
    expect(row("19 seg")).toHaveTextContent("Férias");
    expect(cellsOf(row("Total até 31/10"))).toEqual([
      "Total até 31/10",
      "100h00",
      "89h04",
      "−10h5610 horas e 56 minutos a menos",
      "",
    ]);
    expect(cellsOf(row("Total do mês"))).toEqual(["Total do mês", "89h04", "13 dias com marcação"]);

    const totals = screen.getByRole("region", { name: "Outubro" });
    expect(totals).toHaveTextContent("Previsto 100h00 · Trabalhado 89h04 · Diferença −10h56");
    expect(within(totals).getByText(COUNTS)).toBeInTheDocument();
    expect(within(totals).getByText(NOTE)).toBeInTheDocument();
    expect(
      screen.getByText(
        "Outubro de 2026: 13 dias com marcação, 89h04, previsto 100h00, diferença 10 horas e 56 minutos a menos.",
      ),
    ).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("gives a day still open no difference, and says from which day the hours count", async () => {
    vi.setSystemTime(new Date(TODAY));
    serveSheet(
      aComparedSheet({
        days: SO_FAR.days.map((day) =>
          day.date < "2026-10-05" ? { ...day, expected_minutes: null, difference_minutes: null } : day,
        ),
        totals: {
          until: "2026-10-15",
          hours: { expected_minutes: 4_080, worked_minutes: 3_420, difference_minutes: -660, from: "2026-10-05" },
          situations: SO_FAR.totals?.situations ?? [],
        },
      }),
      TODAY,
    );
    const { row } = await openSheet();

    expect(cellsOf(row("16 sex")).slice(2, 5)).toEqual(["8h00", "8h04", "—não calculada"]);
    expect(cellsOf(row("02 sex")).slice(2, 5)).toEqual(["—sem horário previsto", "8h00", "—não calculada"]);
    expect(row("Total de 05/10 até 15/10")).toHaveTextContent("68h00");
    expect(screen.getByRole("region", { name: "Outubro, de 05/10 até 15/10" })).toBeInTheDocument();
  });

  it("stays as it was without expected hours", async () => {
    serveSheet(aSheet(), NOVEMBER);
    const { table, row } = await openSheet();

    expect(headersOf(table)).toEqual(["Dia", "Marcações", "Horas", "Situação", "Ações"]);
    expect(cellsOf(row("15 qui"))).toEqual(["15 qui", "Sem marcação", "—não informado", "", ""]);
    expect(within(table).queryByText(/^Total (até|de) /)).not.toBeInTheDocument();
    expect(screen.queryByText(NOTE)).not.toBeInTheDocument();
  });

  it("only adds the word of an absence when nothing else is expected", async () => {
    serveSheet(ONLY_VACATION, NOVEMBER);
    const { table, row } = await openSheet();

    expect(headersOf(table)).toEqual(["Dia", "Marcações", "Horas", "Situação", "Ações"]);
    expect(cellsOf(row("20 ter"))).toEqual(["20 ter", "—sem marcação", "—não informado", "Férias", ""]);
    expect(screen.queryByText(NOTE)).not.toBeInTheDocument();
  });
});

describe("the sheet's menus", () => {
  it.each([
    ["registered", MANAGER, ["Horário previsto", "Registrar ausência"], ["Ver as marcações", "Incluir marcação", "Registrar ausência"]],
    ["registered", ["time_punch:read"], [], ["Ver as marcações"]],
    ["day_laborer", MANAGER, [], ["Ver as marcações", "Incluir marcação"]],
    ["contractor", MANAGER, [], ["Ver as marcações", "Incluir marcação"]],
  ] as const)("offer a %s with %j the right items", async (employee_kind, permissions, ofThePage, ofTheDay) => {
    serveSheet(aSheet({ employee_kind }), NOVEMBER);
    const { user, openDay } = await openSheet(permissions);

    await openDay("13/10/2026");
    expect(itemNames()).toEqual(ofTheDay);
    await closeMenu();
    if (ofThePage.length === 0) {
      expect(screen.queryByRole("button", { name: "Mais ações" })).not.toBeInTheDocument();
      return;
    }
    await user.click(screen.getByRole("button", { name: "Mais ações" }));
    expect(itemNames()).toEqual(ofThePage);
  });

  it("registers an absence on the row's day, and shows it", async () => {
    let sheet = aComparedSheet();
    serveSheet(() => sheet, NOVEMBER);
    const bodies: Record<string, unknown>[] = [];
    server.use(
      http.post("/employees/{id}/absences", async ({ request, response }) => {
        bodies.push(await jsonOf(request));
        const saved = { id: "absence-4", kind: "absence" as const, starts_on: "2026-10-13", ends_on: "2026-10-13" };
        sheet = aComparedSheet({
          days: sheet.days.map((day) => (day.date === "2026-10-13" ? { ...day, situation: saved.kind, absence_id: saved.id } : day)),
          absences: [saved, ...OCTOBER_ABSENCES],
        });
        return response(201).json({ data: saved });
      }),
    );
    const { user, openDay, row } = await openSheet();
    await openDay("13/10/2026");
    await user.click(screen.getByRole("menuitem", { name: "Registrar ausência" }));

    const dialog = within(await screen.findByRole("dialog", { name: "Registrar ausência de José da Silva" }));
    expect(dialog.getByLabelText("Primeiro dia")).toHaveValue("13/10/2026");
    await user.click(dialog.getByRole("radio", { name: "Falta" }));
    await user.click(dialog.getByRole("button", { name: "Registrar" }));

    await waitFor(() => expect(cellsOf(row("13 ter"))[5]).toBe("Falta"));
    expect(bodies).toEqual([{ kind: "absence", starts_on: "2026-10-13", ends_on: "2026-10-13" }]);
    await openDay("13/10/2026");
    expect(itemNames()).toEqual(["Ver as marcações", "Incluir marcação", "Remover ausência"]);
  });

  it("opens the schedule, and an absence on the first day of a month that is over", async () => {
    serveSheet(aComparedSheet(), NOVEMBER);
    server.use(http.get("/employees/{id}/work-schedules", ({ response }) => response(200).json({ data: [] })));
    const { user } = await openSheet();

    await user.click(screen.getByRole("button", { name: "Mais ações" }));
    await user.click(screen.getByRole("menuitem", { name: "Horário previsto" }));
    const schedule = await screen.findByRole("dialog", { name: "Horário previsto de José da Silva" });
    await user.click(await within(schedule).findByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(schedule).not.toBeInTheDocument());

    await user.click(screen.getByRole("button", { name: "Mais ações" }));
    await user.click(screen.getByRole("menuitem", { name: "Registrar ausência" }));
    const absence = await screen.findByRole("dialog", { name: "Registrar ausência de José da Silva" });
    expect(within(absence).getByLabelText("Primeiro dia")).toHaveValue("01/10/2026");
  });

  it("only says why, in a closed month", async () => {
    serveSheet(aComparedSheet({ closing: aClosing({ month: "2026-10" }) }), NOVEMBER);
    const { user, openDay } = await openSheet();

    const expectClosed = (name: RegExp) => {
      const item = screen.getByRole("menuitem", { name });
      expect(item).toHaveAttribute("aria-disabled", "true");
      expect(item).toHaveTextContent(CLOSED_LINE);
    };
    await openDay("20/10/2026");
    expectClosed(/^Remover ausência/);
    await closeMenu();
    await user.click(screen.getByRole("button", { name: "Mais ações" }));
    expectClosed(/^Horário previsto/);
    expectClosed(/^Registrar ausência/);
  });
});

describe("the removal of an absence", () => {
  async function askToRemove(sheet: () => Sheet) {
    serveSheet(sheet, NOVEMBER);
    const opened = await openSheet();
    await opened.openDay("20/10/2026");
    await opened.user.click(screen.getByRole("menuitem", { name: "Remover ausência" }));
    return { ...opened, dialog: await screen.findByRole("alertdialog", { name: "Remover a ausência?" }) };
  }

  it("says that every day of it goes, shows the refusals, and then removes it", async () => {
    let sheet = aComparedSheet();
    const asked: string[] = [];
    server.use(
      http.delete("/absences/{id}", ({ params, response }) => {
        asked.push(String(params.id));
        if (asked.length === 1) return response(409).json(errorBody("conflict", CONFLICT));
        if (asked.length === 2) return response(422).json(errorBody("month_closed", MONTH_CLOSED));
        sheet = aComparedSheet({
          days: sheet.days.map((day) => (day.absence_id === params.id ? { ...day, situation: null, absence_id: null } : day)),
          absences: OCTOBER_ABSENCES.slice(0, 2),
        });
        return response(204).empty();
      }),
    );
    const { user, dialog, row } = await askToRemove(() => sheet);
    expect(dialog).toHaveAccessibleDescription(
      "Férias de 19/10 a 30/10. O período inteiro é removido. Para mudar, registre de novo.",
    );
    const remove = within(dialog).getByRole("button", { name: "Remover" });
    await user.click(remove);
    expect(await within(dialog).findByText(CONFLICT)).toBeInTheDocument();
    await user.click(remove);
    expect(await within(dialog).findByText(MONTH_CLOSED)).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await user.click(remove);

    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(asked).toEqual(["absence-3", "absence-3", "absence-3"]);
    expect(notify.success).toHaveBeenCalledWith("Ausência removida.");
    await waitFor(() => expect(row("20 ter")).not.toHaveTextContent("Férias"));
  });

  it("says that somebody else had already removed it", async () => {
    server.use(http.delete("/absences/{id}", ({ response }) => response(404).json(NOT_FOUND)));
    const { user, dialog } = await askToRemove(() => aComparedSheet());
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(notify.info).toHaveBeenCalledWith("Essa ausência já tinha sido removida.");
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("finds an absence on a day that the sheet doesn't explain with it", async () => {
    const days = aComparedSheet().days.map((day) => (day.date === "2026-10-20" ? aDay(day.date) : day));
    const { dialog } = await askToRemove(() => aComparedSheet({ days }));
    expect(dialog).toHaveAccessibleDescription(/^Férias de 19\/10 a 30\/10\./);
  });
});

describe("the coming months", () => {
  beforeEach(() => {
    vi.setSystemTime(new Date(TODAY));
  });

  it("open for a registered employee, where an absence registered ahead is removed", async () => {
    const vacation = { id: "absence-4", kind: "vacation", starts_on: "2026-11-03", ends_on: "2026-11-12" } as const;
    const first = aDay("2026-11-03", [], { situation: "vacation", absence_id: vacation.id });
    serveSheet(
      (month) => (month === "2026-11" ? aSheet({ month, days: [first], absences: [vacation] }) : aSheet()),
      TODAY,
    );
    const { user } = await openSheet();
    await user.click(screen.getByRole("button", { name: "Próximo mês" }));
    const november = await screen.findByRole("table", { name: "Ponto de novembro de 2026" });
    await waitFor(() => expect(within(november).getByRole("row", { name: /^03 ter/ })).toHaveTextContent("Férias"));
    expect(
      screen.getByRole("heading", { name: /^Situação:\s*Folha de novembro: o mês ainda não começou$/ }),
    ).toBeInTheDocument();
    expect(screen.getByText("Você já pode ver aqui as ausências registradas para este mês.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /folha/i })).not.toBeInTheDocument();
    await user.click(within(november).getByRole("button", { name: "Ações do dia 03/11/2026" }));
    expect(itemNames()).toEqual(["Ver as marcações", "Remover ausência"]);
    await user.click(screen.getByRole("menuitem", { name: "Remover ausência" }));
    expect(await screen.findByRole("alertdialog")).toHaveAccessibleDescription(/^Férias de 03\/11 a 12\/11\./);
  });

  it.each([
    ["16/10/2026", ["Ver as marcações", "Incluir marcação", "Registrar ausência"], 1],
    ["17/10/2026", ["Ver as marcações", "Registrar ausência"], 0],
  ] as const)("take no punch, which is included only until today: %s", async (date, items, buttons) => {
    serveSheet(aSheet(), TODAY);
    servePunches([]);
    const { user, openDay } = await openSheet();
    await openDay(date);
    expect(itemNames()).toEqual(items);
    await user.click(screen.getByRole("menuitem", { name: "Ver as marcações" }));
    const day = within(await screen.findByRole("dialog", { name: `Marcações de José da Silva em ${date}` }));
    expect(day.queryAllByRole("button", { name: "Incluir marcação" })).toHaveLength(buttons);
  });

  it("don't open for who has no absences", async () => {
    serveSheet(aSheet({ employee_kind: "day_laborer" }), TODAY);
    await openSheet();
    expect(screen.getByRole("button", { name: "Próximo mês" })).toBeDisabled();
  });
});

describe("Meu ponto", () => {
  beforeEach(() => {
    vi.setSystemTime(new Date(TODAY));
    serveOwnEmployee(anEmployee());
  });

  it("shows the employee the same figures and words, and nothing to change", async () => {
    serveSheet(SO_FAR, TODAY);
    servePunches([]);
    renderPage(<MyTimePage />);

    const totals = await screen.findByRole("region", { name: "Outubro, até 15/10" });
    expect(totals).toHaveTextContent("Previsto 88h00 · Trabalhado 77h00 · Diferença −11h00");
    expect(within(totals).getByText("1 feriado, 1 falta justificada, 1 dia sem marcação")).toBeInTheDocument();
    expect(within(totals).getByText(NOTE)).toBeInTheDocument();

    expect(screen.getByRole("region", { name: "Ausências até 30/11" })).toHaveTextContent(
      /^Ausências até 30\/11Folga em 17\/10Férias de 19\/10 a 30\/10$/,
    );

    const items = screen.getAllByRole("listitem");
    expect(items).toHaveLength(16);
    expect(items[0]).toHaveTextContent("Previsto8h00Trabalhado8h04Diferença—não calculada");
    expect(items[2]).toHaveTextContent("14 quaFalta justificadaPrevisto8h00Trabalhado0h00Diferença−8h008 horas a menos");
    expect(within(items[2]).queryByRole("button")).not.toBeInTheDocument();
    expect(within(items[3]).getAllByText("Sem marcação")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: /ações|ausência|Horário previsto/i })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);

    await userEvent.click(
      screen.getByRole("button", {
        name: "12 de outubro, segunda-feira, 5h00 trabalhadas, previsto 0h00, diferença: 5 horas a mais, feriado",
      }),
    );
    const day = await screen.findByRole("dialog", { name: "segunda-feira, 12/10/2026" });
    expect(day).toHaveTextContent("Previsto: 0h00 · Diferença: +5h00");
  });

  it("shows next month's absences too, and one that crosses the months only once", async () => {
    const vacation = { id: "absence-4", kind: "vacation", starts_on: "2026-10-28", ends_on: "2026-11-06" } as const;
    const dayOff = { id: "absence-5", kind: "day_off", starts_on: "2026-11-20", ends_on: "2026-11-20" } as const;
    const months = serveSheet(
      (month) =>
        month === "2026-11"
          ? aSheet({ month, days: [], absences: [vacation, dayOff] })
          : aSheet({ absences: [OCTOBER_ABSENCES[0], vacation] }),
      TODAY,
    );
    renderPage(<MyTimePage />);

    const ahead = await screen.findByRole("region", { name: "Ausências até 30/11" });
    await waitFor(() =>
      expect(ahead).toHaveTextContent(/^Ausências até 30\/11Férias de 28\/10 a 06\/11Folga em 20\/11$/),
    );
    expect([...months.bodies].sort()).toEqual(["2026-10", "2026-11"]);
  });

  it.each([
    ["in a month that is over", "registered", "?mes=2026-09", "2026-09"],
    ["for a diarista", "day_laborer", "", "2026-10"],
  ] as const)("doesn't look ahead %s", async (_case, kind, searchParams, month) => {
    serveOwnEmployee(anEmployee({ kind }));
    const vacation = { id: "absence-4", kind: "vacation", starts_on: "2026-09-28", ends_on: "2026-10-20" } as const;
    const months = serveSheet(
      aSheet({
        month,
        employee_kind: kind,
        days: [aDay(`${month}-10`, OCT_16_PAIRS)],
        absences: kind === "registered" ? [vacation] : [],
      }),
      TODAY,
    );
    renderPage(<MyTimePage />, { searchParams });
    expect(await screen.findAllByRole("listitem")).not.toHaveLength(0);
    expect(screen.queryByRole("region", { name: /^Ausências até/ })).not.toBeInTheDocument();
    expect(months.bodies).toEqual([month]);
  });

  it("says that it couldn't read next month, with the month still there", async () => {
    let fails = true;
    const dayOff = { id: "absence-5", kind: "day_off", starts_on: "2026-11-20", ends_on: "2026-11-20" } as const;
    server.use(
      http.get("/employees/me/time-sheets/{month}", ({ params, response }) => {
        const coming = params.month === "2026-11";
        if (coming && fails) return response.untyped(HttpResponse.error());
        const data = coming ? aSheet({ month: "2026-11", days: [], absences: [dayOff] }) : aSheet();
        return response(200).json({ data, meta: { server_time: TODAY, last_punch_id: null } });
      }),
    );
    renderPage(<MyTimePage />);

    const ahead = await screen.findByRole("region", { name: "Ausências até 30/11" });
    expect(within(ahead).getByText("Não foi possível ver as ausências do mês que vem.")).toBeInTheDocument();
    expect(screen.getAllByRole("listitem")).toHaveLength(16);
    fails = false;
    await userEvent.click(within(ahead).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(ahead).toHaveTextContent(/^Ausências até 30\/11Folga em 20\/11$/));
  });

  it("isn't empty in a month with only an absence, and stays as it was without expected hours", async () => {
    serveSheet(
      aSheet({
        days: [aDay("2026-10-15", [], { situation: "day_off", absence_id: "absence-2" })],
        absences: [{ ...OCTOBER_ABSENCES[1], starts_on: "2026-10-15", ends_on: "2026-10-15" }],
        totals: { until: "2026-10-15", hours: null, situations: [{ situation: "day_off", days: 1 }] },
      }),
      TODAY,
    );
    renderPage(<MyTimePage />);

    const items = await screen.findAllByRole("listitem");
    expect(items[1]).toHaveTextContent(/^15 quiFolga$/);
    expect(screen.queryByText("Nenhum ponto em outubro de 2026")).not.toBeInTheDocument();
    expect(screen.queryByText("Previsto")).not.toBeInTheDocument();
    expect(screen.queryByText(NOTE)).not.toBeInTheDocument();
  });
});

describe("the closing", () => {
  it("tells the days without a punch and without an absence, and closes the month all the same", async () => {
    serveSheet(aComparedSheet(), NOVEMBER);
    let closed = 0;
    server.use(
      http.post("/employees/{id}/time-sheets/{month}/close", ({ response }) => {
        closed += 1;
        return response(200).json({ data: aClosing({ month: "2026-10" }) });
      }),
    );
    const { user } = await openSheet();
    await user.click(screen.getByRole("button", { name: "Fechar o mês de outubro de 2026" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getByText("Sem marcação e sem ausência registrada: 13/10. A folha fecha assim.")).toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "Fechar mês" }));
    await waitFor(() => expect(closed).toBe(1));
  });

  it("reads the sheet again when an absence changes while it closes", async () => {
    let sheet = aComparedSheet();
    serveSheet(() => sheet, NOVEMBER);
    server.use(
      http.post("/employees/{id}/time-sheets/{month}/close", ({ response }) => {
        sheet = aComparedSheet({
          days: sheet.days.map((day) =>
            day.date === "2026-10-14" ? { ...day, situation: "missing" as const, absence_id: null } : day,
          ),
          absences: OCTOBER_ABSENCES.slice(1),
        });
        return response(409).json(errorBody("conflict", CONFLICT));
      }),
    );
    const { user } = await openSheet();
    await user.click(screen.getByRole("button", { name: "Fechar o mês de outubro de 2026" }));
    const dialog = within(await screen.findByRole("dialog"));
    await user.click(dialog.getByRole("button", { name: "Fechar mês" }));
    expect(
      await dialog.findByText("Sem marcação e sem ausência registrada: 13/10, 14/10. A folha fecha assim."),
    ).toBeInTheDocument();
    expect(dialog.getByText(CONFLICT)).toBeInTheDocument();
  });

  it("says nothing when every day is explained", async () => {
    serveSheet(aSheet(), NOVEMBER);
    const { user } = await openSheet();
    await user.click(screen.getByRole("button", { name: "Fechar o mês de outubro de 2026" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getByLabelText("Data da assinatura")).toBeInTheDocument();
    expect(dialog.queryByText(/sem ausência registrada/)).not.toBeInTheDocument();
  });
});

describe("the printed sheet", () => {
  const print = async (sheet: Sheet) => {
    serveSheet(sheet, NOVEMBER);
    renderPage(<TimeSheetPrintPage id={EMPLOYEE_ID} month="2026-10" />);
    const paper = await screen.findByRole("article");
    const table = within(paper).getByRole("table");
    return { paper, table, row: (day: string) => within(table).getByRole("row", { name: new RegExp(`^${day}`) }) };
  };

  it("has the expected hours, the difference, the day's word, and the totals before the signatures", async () => {
    const days = aComparedSheet().days.map((day) =>
      day.date === "2026-10-12"
        ? { ...day, pairs: day.pairs.map((pair) => ({ ...pair, saida: pair.saida && { ...pair.saida, adjusted: true } })) }
        : day,
    );
    const { paper, table, row } = await print(aComparedSheet({ days }));

    expect(headersOf(table)).toEqual([
      "José da Silva · 10/2026",
      "Dia",
      "Marcações",
      "Previsto",
      "Horas",
      "Diferença",
      "Observação",
    ]);
    expect(cellsOf(row("12 seg"))).toEqual([
      "12 seg",
      "08:00 → 13:00*",
      "0h00",
      "5h00",
      "+5h005 horas a mais",
      "Feriado, Ajustada",
    ]);
    expect(cellsOf(row("13 ter")).at(-1)).toBe("Sem marcação");
    expect(cellsOf(row("19 seg"))).toEqual(["19 seg", "—", "0h00", "—", "0h00nenhuma", "Férias"]);
    expect(paper).toHaveTextContent("Total do mês: 89h04 em 13 dias com marcação");
    expect(paper).toHaveTextContent("Total até 31/10: Previsto 100h00 · Horas 89h04 · Diferença −10h56");
    expect(within(paper).getByText(COUNTS)).toBeInTheDocument();
    const declaration = within(paper).getByText(/^Declaro que as marcações acima/);
    expect(within(paper).getByText(NOTE).compareDocumentPosition(declaration)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    expect(declaration.closest("section")).toHaveTextContent(/Folha de 10\/2026\. Declaro que as marcações .*Empregador/);
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("stays as it was without expected hours, with only the word of an absence", async () => {
    const { paper, table, row } = await print(ONLY_VACATION);

    expect(headersOf(table)).toEqual(["José da Silva · 10/2026", "Dia", "Marcações", "Horas", "Observação"]);
    expect(cellsOf(row("20 ter"))).toEqual(["20 ter", "—", "—", "Férias"]);
    expect(within(paper).queryByText(NOTE)).not.toBeInTheDocument();
  });
});
