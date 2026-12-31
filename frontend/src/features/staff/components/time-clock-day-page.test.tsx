import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { OCT_16_PAIRS, aDayEmployee, aPair, aPunch, anAdjustment, anEmployee } from "../test/factories";
import { SERVER_TIME, jsonOf, renderPage, serveEmployees, servePunches } from "../test/helpers";
import { TimeClockDayPage } from "./time-clock-day-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Day = components["schemas"]["TimeSheetDayData"];

function serveDay(day: Partial<Day> = {}) {
  const dates: string[] = [];
  server.use(
    http.get("/time-sheets/day", ({ request, response }) => {
      const date = new URL(request.url).searchParams.get("date") ?? "2026-10-16";
      dates.push(date);
      return response(200).json({
        data: { date, employees: [], days_to_check: [], ...day },
        meta: { server_time: SERVER_TIME },
      });
    }),
  );
  return dates;
}

const jose = aDayEmployee();
const maria = aDayEmployee({ employee_id: "e2", employee_name: "Maria Souza", pairs: [] });
const antonio = aDayEmployee({
  employee_id: "e3",
  employee_name: "Antônio Lima",
  kind: "day_laborer",
  pairs: [aPair("2026-10-16T09:00:00Z", null, { in_progress: true })],
});

describe("TimeClockDayPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(SERVER_TIME));
  });
  afterEach(() => vi.useRealTimers());

  it("shows how many days there are to check and opens the ones past the fifth", async () => {
    serveDay({
      days_to_check: Array.from({ length: 7 }, (_, index) => ({
        employee_id: jose.employee_id,
        employee_name: "José da Silva",
        date: `2026-10-${16 - index}`,
        reasons: ["long_pair" as const],
      })),
    });
    renderPage(<TimeClockDayPage />);
    const user = userEvent.setup();

    expect(await screen.findByText("Marcações para conferir (7)")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /^Ver o dia/ })).toHaveLength(5);
    await user.click(screen.getByRole("button", { name: "Ver todas (7)" }));
    expect(screen.getAllByRole("button", { name: /^Ver o dia/ })).toHaveLength(7);
    await user.click(screen.getByRole("button", { name: "Ver menos" }));
    expect(screen.getAllByRole("button", { name: /^Ver o dia/ })).toHaveLength(5);
  });

  it("shows each employee's pairs, hours, and situation for today, with the days to check", async () => {
    const dates = serveDay({
      employees: [jose, maria, antonio],
      days_to_check: [
        { employee_id: jose.employee_id, employee_name: "José da Silva", date: "2026-10-13", reasons: ["long_pair"] },
        { employee_id: "e5", employee_name: "Pedro Alves", date: "2026-10-09", reasons: ["incomplete"] },
      ],
    });
    serveEmployees([anEmployee({ id: "e8", partner_name: "Luís Diarista", kind: "day_laborer", admitted_on: "2026-05-01" })]);
    renderPage(<TimeClockDayPage />);

    const table = await screen.findByRole("table", { name: "Ponto de 16/10/2026" });
    const rows = within(table).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("José da Silva");
    expect(rows[1]).toHaveTextContent("07:58 → 11:30");
    expect(rows[1]).toHaveTextContent("8h04");
    expect(rows[2]).toHaveTextContent("Sem marcação ainda");
    expect(rows[3]).toHaveTextContent("06:00 → …");
    expect(rows[3]).toHaveTextContent("Em andamento");
    expect(screen.getByText("3 funcionários · 1 em andamento · 1 sem marcação")).toBeInTheDocument();
    expect(screen.getByText("José da Silva · 13/10/2026 · jornada com mais de 12 horas")).toBeInTheDocument();
    expect(screen.getByText("Pedro Alves · 09/10/2026 · marcação incompleta")).toBeInTheDocument();
    expect(dates[0]).toBe("2026-10-16");
    expect(screen.getByRole("button", { name: "Próximo dia" })).toBeDisabled();
    expect(await screen.findByRole("button", { name: "Mostrar os diaristas sem marcação neste dia (1)" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);

    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Ver o dia 13/10/2026 de José da Silva" }));
    await waitFor(() => expect(dates.at(-1)).toBe("2026-10-13"));
  });

  it("says a registered absence in place of a missing punch, and doesn't count it as one", async () => {
    const away = (employee_id: string, employee_name: string, situation: Day["employees"][number]["situation"]) =>
      aDayEmployee({ employee_id, employee_name, situation, pairs: [] });
    serveDay({
      employees: [
        away("e1", "João Lima", "vacation"),
        away("e2", "Maria Souza", "day_off"),
        away("e3", "Ana Souza", null),
        away("e4", "Rui Alves", "justified_absence"),
        away("e5", "Caio Reis", "absence"),
        aDayEmployee({ situation: "vacation" }),
      ],
    });
    serveEmployees([]);
    renderPage(<TimeClockDayPage />);

    const table = await screen.findByRole("table", { name: "Ponto de 16/10/2026" });
    const items = screen.getAllByRole("listitem");
    for (const [name, word] of [
      ["João Lima", "Férias"],
      ["Maria Souza", "Folga"],
      ["Rui Alves", "Falta justificada"],
      ["Caio Reis", "Falta"],
    ]) {
      const row = within(table).getByRole("row", { name: new RegExp(name) });
      expect(row).toHaveTextContent(word);
      expect(row).not.toHaveTextContent("Sem marcação");
      const item = items.find((element) => element.textContent?.includes(name));
      expect(item).toHaveTextContent(word);
      expect(item).not.toHaveTextContent(/sem marcação/i);
    }
    expect(within(table).getByRole("row", { name: /Ana Souza/ })).toHaveTextContent("Sem marcação ainda");
    const worked = within(table).getByRole("row", { name: /José da Silva/ });
    expect(worked).toHaveTextContent("8h04");
    expect(worked).not.toHaveTextContent("Férias");
    expect(screen.getByText("6 funcionários · 0 em andamento · 1 sem marcação")).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it.each([
    {
      day: "a holiday",
      date: "2026-10-12",
      title: "Ponto de 12/10/2026",
      home: "holiday",
      worked: "holiday",
      shown: ["—sem marcação", "Feriado"],
      summary: "2 funcionários · 0 sem marcação",
    },
    {
      day: "a day that misses a punch",
      date: "2026-10-13",
      title: "Ponto de 13/10/2026",
      home: "missing",
      worked: null,
      shown: ["Sem marcação", "Sem marcação"],
      summary: "2 funcionários · 1 sem marcação",
    },
  ] as const)("shows on $day who stayed home, and the punches of who came", async ({ date, title, home, worked, shown, summary }) => {
    serveDay({
      employees: [
        aDayEmployee({ employee_id: "e2", employee_name: "Maria Souza", situation: home, pairs: [] }),
        aDayEmployee({ situation: worked, pairs: [aPair(`${date}T11:00:00Z`, `${date}T16:00:00Z`)] }),
      ],
    });
    serveEmployees([]);
    renderPage(<TimeClockDayPage />, { searchParams: `?dia=${date}` });

    const table = await screen.findByRole("table", { name: title });
    const cellsOf = (name: RegExp) =>
      within(within(table).getByRole("row", { name })).getAllByRole("cell").map((cell) => cell.textContent);
    const stayed = cellsOf(/Maria Souza/);
    expect([stayed[1], stayed[3]]).toEqual(shown);
    const came = cellsOf(/José da Silva/);
    expect([came[1], came[3]]).toEqual(["08:00 → 13:00", ""]);
    expect(screen.getByText(summary)).toBeInTheDocument();
  });

  it("says every reason a day is to check", async () => {
    serveDay({
      days_to_check: [
        { employee_id: jose.employee_id, employee_name: "José da Silva", date: "2026-10-13", reasons: ["long_pair", "chosen_role"] },
      ],
    });
    renderPage(<TimeClockDayPage />);

    expect(
      await screen.findByText("José da Silva · 13/10/2026 · jornada com mais de 12 horas · o funcionário escolheu Entrada ou Saída"),
    ).toBeInTheDocument();
    expect(screen.getByText("Confira se faltou uma Saída · Aceite a escolha ou volte à ordem do sistema")).toBeInTheDocument();
  });

  it("shows a diarista who must punch as absent, out of the group of who did not come", async () => {
    serveDay({ employees: [aDayEmployee({ employee_id: "e8", employee_name: "Luís Diarista", kind: "day_laborer", pairs: [] })] });
    serveEmployees([
      anEmployee({ id: "e8", partner_name: "Luís Diarista", kind: "day_laborer", admitted_on: "2026-05-01", expected_to_punch: true }),
      anEmployee({ id: "e9", partner_name: "Rui Diarista", kind: "day_laborer", admitted_on: "2026-05-01" }),
    ]);
    renderPage(<TimeClockDayPage />);

    const table = await screen.findByRole("table", { name: "Ponto de 16/10/2026" });
    const row = within(table).getAllByRole("row")[1];
    expect(row).toHaveTextContent("Luís Diarista");
    expect(row).toHaveTextContent("Sem marcação ainda");
    expect(await screen.findByRole("button", { name: "Mostrar os diaristas sem marcação neste dia (1)" })).toBeInTheDocument();
  });

  it("does not say nobody worked when nobody had to punch", async () => {
    serveDay();
    serveEmployees([]);
    renderPage(<TimeClockDayPage />);

    expect(await screen.findByText("Ninguém bateu o ponto nem precisava bater em 16/10/2026.")).toBeInTheDocument();
  });

  it("closes the page without time_punch:read", async () => {
    serveDay();
    renderPage(<TimeClockDayPage />, { membership: restrictedTo("employee:read") });
    expect(await screen.findByText(/permissão/i)).toBeInTheDocument();
  });

  it("includes a forgotten punch in Brasília time with a reason", async () => {
    serveDay({ employees: [jose] });
    serveEmployees([]);
    servePunches([]);
    const bodies: Record<string, unknown>[] = [];
    server.use(
      http.post("/employees/{id}/time-punches", async ({ request, response }) => {
        bodies.push(await jsonOf(request));
        return response(201).json({ data: aPunch("new", "2026-10-16T20:30:00Z", { origin: "manager" }) });
      }),
    );
    renderPage(<TimeClockDayPage />);
    const user = userEvent.setup();
    await user.click((await screen.findAllByRole("button", { name: "Ações de José da Silva" }))[0]);
    await user.click(screen.getByRole("menuitem", { name: "Incluir marcação" }));
    const dialog = await screen.findByRole("dialog", { name: "Incluir marcação para José da Silva" });
    await user.click(within(dialog).getByRole("button", { name: "Incluir marcação" }));
    expect(await within(dialog).findByText("Informe a hora.")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe o motivo do ajuste.")).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Hora"), "1730");
    await user.type(within(dialog).getByLabelText("Motivo"), "Esqueceu de bater a saída");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Incluir marcação" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(Date.parse(String(bodies[0]?.punched_at))).toBe(Date.parse("2026-10-16T20:30:00Z"));
    expect(bodies[0]?.reason).toBe("Esqueceu de bater a saída");
  });

  it("opens the day's punches with their history and refuses a change into a closed month", async () => {
    const entrada = OCT_16_PAIRS[0].entrada.punch_id;
    serveDay({ employees: [jose] });
    serveEmployees([]);
    servePunches([
      aPunch(entrada, "2026-10-16T10:58:00Z"),
      aPunch(OCT_16_PAIRS[0].saida?.punch_id ?? "", "2026-10-16T14:30:00Z", { adjusted: true, adjustments: [anAdjustment({ before: "2026-10-16T14:40:00Z", after: "2026-10-16T14:30:00Z" })] }),
    ]);
    server.use(
      http.patch("/time-punches/{id}", ({ response }) =>
        response(422).json(errorBody("month_closed", "Este mês já foi fechado. Para ajustar, o dono precisa reabrir o mês.")),
      ),
    );
    renderPage(<TimeClockDayPage />);
    const user = userEvent.setup();
    await user.click((await screen.findAllByRole("button", { name: "Ações de José da Silva" }))[0]);
    await user.click(screen.getByRole("menuitem", { name: "Ver as marcações do dia" }));

    const sheet = await screen.findByRole("dialog", { name: "Marcações de José da Silva em 16/10/2026" });
    expect(await within(sheet).findByText("Marcada às 07:58 pelo funcionário.")).toBeInTheDocument();
    expect(within(sheet).getByText("11:40 → 11:30 · Ana Souza · 17/10/2026 14:32. Motivo: Relógio do celular atrasado.")).toBeInTheDocument();
    await user.click(within(sheet).getByRole("button", { name: "Alterar a marcação das 07:58" }));

    const dialog = await screen.findByRole("dialog", { name: "Alterar a marcação das 07:58" });
    await user.type(within(dialog).getByLabelText("Motivo"), "Relógio atrasado");
    await user.click(within(dialog).getByRole("button", { name: "Alterar marcação" }));
    expect(await within(dialog).findByText("Informe um horário diferente do atual.")).toBeInTheDocument();
    const time = within(dialog).getByLabelText("Hora");
    await user.clear(time);
    await user.type(time, "0750");
    await user.click(within(dialog).getByRole("button", { name: "Alterar marcação" }));
    expect(
      await within(dialog).findByText(
        "Este mês já foi fechado. Para ajustar, o dono precisa reabrir o mês.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Alterar marcação" })).toBeDisabled();
  });

  it("accepts the role the employee picked, or goes back to the system's with a reason", async () => {
    const picked = OCT_16_PAIRS[0].entrada.punch_id;
    serveDay({ employees: [jose] });
    serveEmployees([]);
    servePunches([aPunch(picked, "2026-10-16T10:58:00Z", { chosen_role: "entrada" })]);
    const bodies: Record<string, unknown>[] = [];
    server.use(
      http.post("/time-punches/{id}/check-role", async ({ request, response }) => {
        bodies.push(await jsonOf(request));
        return response(200).json({ data: aPunch(picked, "2026-10-16T10:58:00Z") });
      }),
    );
    renderPage(<TimeClockDayPage />);
    const user = userEvent.setup();
    await user.click((await screen.findAllByRole("button", { name: "Ações de José da Silva" }))[0]);
    await user.click(screen.getByRole("menuitem", { name: "Ver as marcações do dia" }));
    const sheet = await screen.findByRole("dialog", { name: "Marcações de José da Silva em 16/10/2026" });
    expect(
      await within(sheet).findByText("O funcionário escolheu Entrada, diferente da sugestão do sistema. Falta conferir."),
    ).toBeInTheDocument();

    await user.click(within(sheet).getByRole("button", { name: "Aceitar a escolha da marcação das 07:58" }));
    await waitFor(() => expect(bodies).toEqual([{ accept: true, version: 1 }]));
    const back = within(sheet).getByRole("button", { name: "Usar a ordem do sistema na marcação das 07:58" });
    await waitFor(() => expect(back).toBeEnabled());
    await user.click(back);
    const dialog = await screen.findByRole("dialog", { name: "Usar a ordem do sistema na marcação das 07:58?" });
    await user.type(within(dialog).getByLabelText("Motivo"), "Era a saída");
    await user.click(within(dialog).getByRole("button", { name: "Usar a ordem do sistema" }));
    await waitFor(() => expect(bodies[1]).toEqual({ accept: false, reason: "Era a saída", version: 1 }));
  });
});
