import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { currentMonthInBrasilia, formatYearMonth } from "@/lib/month";
import { DEFAULT_STALE_TIME } from "@/lib/query-client";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { employeePaymentKeys } from "../api/keys";
import { DAY_LABORER_ID, EMPLOYEE_ID, EMPLOYEE_PAYMENT_ID, anEmployeePayment, serveEmployeePayment, serveEmployeePayments } from "../test/employee-payments";
import { lastQuery, renderPage } from "../test/helpers";
import { MonthSalariesPage } from "./month-salaries-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

const month = currentMonthInBrasilia();
const EDIT = "Acréscimos e descontos de José da Silva";

const withLines = anEmployeePayment({
  origin: "scheduled_salary",
  reference_month: month,
  amount: 235_000,
  gross_amount: 300_000,
  salary_lines: [
    { name: "INSS", kind: "deduct", amount: 25_000, notes: null, repeating: false, rate: null },
    { name: "Hora extra", kind: "add", amount: 10_000, notes: null, repeating: false, rate: null },
  ],
});

function cells(name: string): string[] {
  const row = screen.getByRole("rowheader", { name }).closest("tr") as HTMLElement;
  return within(row)
    .getAllByRole("cell")
    .map((cell) => (cell.textContent ?? "").replace(/\u00a0/g, " ").replace("−", "-"));
}

describe("MonthSalariesPage", () => {
  it("shows what adds, what is taken off, the vales and what is left to pay", async () => {
    const list = serveEmployeePayments(() => [withLines]);
    const { container } = renderPage(<MonthSalariesPage />);

    expect(await screen.findByRole("table", { name: `Salários de ${formatYearMonth(month)}` })).toBeInTheDocument();
    expect(cells("José da Silva").slice(0, 5)).toEqual([
      "R$ 3.000,00",
      "R$ 100,00",
      "-R$ 250,00",
      "-R$ 500,00",
      "R$ 2.350,00",
    ]);
    const query = lastQuery(list);
    expect([query.get("kind"), query.get("status"), query.get("from_month"), query.get("to_month")]).toEqual([
      "salary",
      "registered",
      month,
      month,
    ]);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("says where the vales came from and what is left for the next salary (#183, AC-15)", async () => {
    const other = (reference: string, amount: number) => ({ advance_id: reference, month: reference, amount });
    const salary = {
      origin: "scheduled_salary",
      reference_month: month,
      gross_amount: 300_000,
    };
    serveEmployeePayments(() => [
      anEmployeePayment({ ...salary, id: "ana", employee_name: "Ana", amount: 1, advances_left: 380_000, advances_waiting: 80_001 }),
      anEmployeePayment({ ...salary, id: "maria", employee_name: "Maria", amount: 1, advances_left: 600_000, advances_waiting: 600_000 }),
      anEmployeePayment({
        ...salary,
        id: "joao",
        employee_name: "João",
        amount: 169_999,
        advances_left: 80_001,
        advances_waiting: 0,
        advances_from_other_months: [other("2025-11", 30_001), other("2025-12", 50_000)],
      }),
    ]);
    renderPage(<MonthSalariesPage />);
    await screen.findByRole("table");
    expect(cells("Ana")[3]).toBe("-R$ 2.999,99Faltam R$ 800,01, no próximo salário");
    expect(cells("Maria")[3]).toBe("-R$ 2.999,99Faltam R$ 6.000,00, nos próximos salários");
    expect(cells("João")[3]).toBe(`-R$ 1.300,01do vale de 11/2025, de 12/2025 e de ${formatYearMonth(month)}`);
  });

  it("sends every line, typed by who edits, and shows the server's refusal", async () => {
    serveEmployeePayments(() => [withLines]);
    const bodies: unknown[] = [];
    server.use(
      http.put("/employee-payments/{id}/salary-lines", async ({ params, request, response }) => {
        expect(params.id).toBe(EMPLOYEE_PAYMENT_ID);
        bodies.push(await request.json());
        if (bodies.length === 1) {
          return response(422).json({
            error: { code: "salary_deductions_exceed", message: "Os descontos passam em R$ 1,00.", field: null },
          });
        }
        return response(200).json({ data: withLines });
      }),
    );
    renderPage(<MonthSalariesPage />);
    await userEvent.click(await screen.findByRole("button", { name: EDIT }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover a linha 2" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Adicionar linha" }));
    await userEvent.type(within(dialog).getByLabelText("Nome 2"), "Farmácia");
    await userEvent.type(within(dialog).getByLabelText("Valor 2"), "3000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    expect(await within(dialog).findByText("Os descontos passam em R$ 1,00.")).toBeInTheDocument();
    expect(bodies[0]).toEqual({
      version: 1,
      lines: [
        { name: "INSS", kind: "deduct", amount: 25_000, notes: null },
        { name: "Farmácia", kind: "deduct", amount: 3_000, notes: null },
      ],
    });
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("says someone else changed the salary and shows the lines of now", async () => {
    serveEmployeePayments(() => [withLines]);
    const bodies: { version: number }[] = [];
    server.use(
      http.put("/employee-payments/{id}/salary-lines", async ({ request, response }) => {
        bodies.push(await request.json());
        if (bodies.length === 1) {
          return response(409).json({ error: { code: "conflict", message: "Mudou.", field: null } });
        }
        return response(200).json({ data: withLines });
      }),
    );
    serveEmployeePayment(() => ({
      ...withLines,
      version: 2,
      salary_lines: [{ name: "Farmácia", kind: "deduct", amount: 15_000, notes: null, repeating: false, rate: null }],
    }));
    renderPage(<MonthSalariesPage />);
    await userEvent.click(await screen.findByRole("button", { name: EDIT }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    expect(await within(dialog).findByText(/Outra pessoa mudou este salário/)).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Nome 1")).toHaveValue("Farmácia");
    expect(within(dialog).queryByLabelText("Nome 2")).not.toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(bodies.map((body) => body.version)).toEqual([1, 2]);
  });

  it("shows what repeats with its calculation and never sends it with the month's lines", async () => {
    const payment = {
      ...withLines,
      amount: 287_500,
      salary_lines: [
        { name: "Desconto", kind: "deduct", amount: 22_500, notes: null, repeating: true, rate: "7.50" },
        { name: "Hora extra", kind: "add", amount: 10_000, notes: null, repeating: false, rate: null },
      ],
    };
    serveEmployeePayments(() => [payment]);
    const bodies: { lines: unknown[] }[] = [];
    server.use(
      http.put("/employee-payments/{id}/salary-lines", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: payment });
      }),
    );
    renderPage(<MonthSalariesPage />);
    await userEvent.click(await screen.findByRole("button", { name: EDIT }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("list", { name: "De todo mês" }).textContent?.replace(/\u00a0/g, " ")).toContain(
      "Desconto (7,50% de R$ 3.000,00)",
    );
    expect(within(dialog).getByRole("status").textContent?.replace(/\u00a0/g, " ")).toBe("A pagar: R$ 2.875,00");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.lines).toEqual([{ name: "Hora extra", kind: "add", amount: 10_000, notes: null }]);
  });

  it("saves what repeats every month from the chosen month on", async () => {
    serveEmployeePayments(() => [withLines]);
    const stored = {
      employee_id: EMPLOYEE_ID,
      version: 3,
      periods: [
        {
          first_month: month,
          lines: [
            { name: "Plano", kind: "deduct", amount: 5_000, rate: null, notes: null, last_month: null },
            { name: "Desconto", kind: "deduct", amount: null, rate: "7.50", notes: null, last_month: null },
          ],
        },
      ],
    };
    const bodies: unknown[] = [];
    server.use(
      http.get("/repeating-salary-lines/{employee_id}", ({ response }) => response(200).json({ data: stored })),
      http.put("/repeating-salary-lines/{employee_id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...stored, version: 4 } });
      }),
    );
    renderPage(<MonthSalariesPage />);
    await userEvent.click(await screen.findByRole("button", { name: /^Todo mês: / }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(await within(dialog).findByRole("button", { name: "Remover a linha 1" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([
      {
        version: 3,
        first_month: month,
        lines: [{ name: "Desconto", kind: "deduct", amount: null, rate: "7.50", notes: null, last_month: null }],
      },
    ]);
  });

  it("opens what repeats of an employee whose month was refused, from that month", async () => {
    serveEmployeePayments(() => []);
    server.use(
      http.get("/repeating-salary-lines/{employee_id}", ({ response }) =>
        response(200).json({ data: { employee_id: EMPLOYEE_ID, version: 0, periods: [] } }),
      ),
    );
    renderPage(<MonthSalariesPage />, { searchParams: `?mes=2026-09&todo_mes=${EMPLOYEE_ID}` });

    const dialog = await screen.findByRole("dialog", { name: "Acréscimos e descontos de todo mês" });
    expect(await within(dialog).findByRole("textbox", { name: /Vale a partir de/ })).toHaveValue("09/2026");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("says what was paid and what is left only of a salary paid in part, automatic or by hand", async () => {
    serveEmployeePayments(() => [
      { ...withLines, employee_name: "Ana", title_has_settlements: true, open_amount: 135_000 },
      { ...withLines, id: "refund-mark", employee_name: "João", title_has_settlements: true, open_amount: 235_000 },
      anEmployeePayment({
        id: "by-hand",
        employee_name: "Maria",
        reference_month: month,
        title_has_settlements: true,
        open_amount: 50_000,
      }),
    ]);
    const { container } = renderPage(<MonthSalariesPage />);

    expect(await screen.findByRole("table")).toBeInTheDocument();
    expect(cells("Ana").slice(4)).toEqual(["R$ 2.350,00Pago R$ 1.000,00, falta R$ 1.350,00", "Todo mês"]);
    expect(cells("João").slice(4)).toEqual(["R$ 2.350,00", "Já tem pagamento: não mudaTodo mês"]);
    expect(cells("Maria").slice(4)).toEqual(["R$ 2.500,00Pago R$ 2.000,00, falta R$ 500,00", "Registrado à mãoTodo mês"]);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("reads the salaries again when the page is opened again", async () => {
    let left = 235_000;
    serveEmployeePayments(() => [{ ...withLines, title_has_settlements: left < 235_000, open_amount: left }]);
    function Visits() {
      const [away, setAway] = useState(false);
      return (
        <>
          <button type="button" onClick={() => setAway(!away)}>
            Trocar de tela
          </button>
          {away ? null : <MonthSalariesPage />}
        </>
      );
    }
    const { queryClient } = renderPage(<Visits />);
    queryClient.setQueryDefaults(employeePaymentKeys.all, { staleTime: DEFAULT_STALE_TIME });
    await screen.findByRole("button", { name: EDIT });

    await userEvent.click(screen.getByRole("button", { name: "Trocar de tela" }));
    left = 135_000;
    await userEvent.click(screen.getByRole("button", { name: "Trocar de tela" }));

    expect(await screen.findByText(/^Pago/)).toBeInTheDocument();
  });

  it("only reads a salary with a payment, one recorded by hand, and for who can't write", async () => {
    serveEmployeePayments(() => [
      { ...withLines, title_has_settlements: true, open_amount: 0 },
      anEmployeePayment({
        id: "01960000-0000-7000-8000-0000000005b2",
        employee_id: DAY_LABORER_ID,
        employee_name: "Antônio Lima",
        reference_month: month,
      }),
    ]);
    const owner = renderPage(<MonthSalariesPage />);
    expect(await screen.findByText("Já tem pagamento: não muda")).toBeInTheDocument();
    expect(screen.getByText("Registrado à mão")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Acréscimos e descontos de/ })).not.toBeInTheDocument();
    owner.unmount();

    serveEmployeePayments(() => [withLines]);
    renderPage(<MonthSalariesPage />, { membership: restrictedTo("employee_payment:read") });
    expect(await screen.findByRole("rowheader", { name: "José da Silva" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: EDIT })).not.toBeInTheDocument();
  });

  it("shows nothing without the permission", () => {
    renderPage(<MonthSalariesPage />, { membership: restrictedTo("title:read") });
    expect(screen.queryByText("Mês do salário")).not.toBeInTheDocument();
  });
});
