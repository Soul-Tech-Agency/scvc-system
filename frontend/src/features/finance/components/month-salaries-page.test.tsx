import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { currentMonthInBrasilia, formatYearMonth } from "@/lib/month";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { DAY_LABORER_ID, EMPLOYEE_PAYMENT_ID, anEmployeePayment, serveEmployeePayment, serveEmployeePayments } from "../test/employee-payments";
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
    { name: "INSS", kind: "deduct", amount: 25_000, notes: null },
    { name: "Hora extra", kind: "add", amount: 10_000, notes: null },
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

  it("sends every line, typed by who edits, and shows the server's refusal", async () => {
    serveEmployeePayments(() => [withLines]);
    const bodies: unknown[] = [];
    server.use(
      http.put("/employee-payments/{id}/salary-lines", async ({ params, request, response }) => {
        expect(params.id).toBe(EMPLOYEE_PAYMENT_ID);
        bodies.push(await request.json());
        if (bodies.length === 1) {
          return response(422).json({
            error: { code: "salary_deductions_exceed", message: "Os descontos passam em R$ 1,00.", field: null, request_id: "r" },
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
          return response(409).json({ error: { code: "conflict", message: "Mudou.", field: null, request_id: "r" } });
        }
        return response(200).json({ data: withLines });
      }),
    );
    serveEmployeePayment(() => ({
      ...withLines,
      version: 2,
      salary_lines: [{ name: "Farmácia", kind: "deduct", amount: 15_000, notes: null }],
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

  it("only reads a salary with a payment, one recorded by hand, and for who can't write", async () => {
    serveEmployeePayments(() => [
      { ...withLines, title_has_settlements: true },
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
    expect(screen.queryByRole("button", { name: /Acréscimos e descontos de/ })).not.toBeInTheDocument();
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
