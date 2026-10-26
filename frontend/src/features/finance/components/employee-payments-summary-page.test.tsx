import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { addMonths, currentMonthInBrasilia, formatYearMonth } from "@/lib/month";
import { seriousAxeViolations } from "@/test/axe";
import { restrictedTo } from "@/test/render";

import { DAY_LABORER_ID, anEmployeeMonth, serveEmployeePaymentSummary } from "../test/employee-payments";
import { lastQuery, renderPage } from "../test/helpers";
import { EmployeePaymentsSummaryPage } from "./employee-payments-summary-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const month = currentMonthInBrasilia();
const last = addMonths(month, -1);

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

describe("EmployeePaymentsSummaryPage", () => {
  it("adds each employee's months, types, and days paid", async () => {
    const summary = serveEmployeePaymentSummary(() => [
      anEmployeeMonth({ month: last, total: 310_000, by_kind: { salary: 250_000, overtime: 60_000 } }),
      anEmployeeMonth({ month, total: 250_000 }),
      anEmployeeMonth({
        employee_id: DAY_LABORER_ID,
        employee_name: "Antônio Lima",
        month,
        total: 45_000,
        by_kind: { daily_wage: 45_000 },
        days: 4.5,
      }),
    ]);
    renderPage(<EmployeePaymentsSummaryPage />);

    const byEmployee = await screen.findByRole("table", { name: "Pagamentos por funcionário e mês" });
    expect(lastQuery(summary).get("from_month")).toBe(addMonths(month, -5));
    expect(lastQuery(summary).get("to_month")).toBe(month);
    const jose = within(byEmployee).getByRole("rowheader", { name: /José da Silva/ }).closest("tr");
    expect(text(jose?.lastElementChild)).toBe("R$ 5.600,00");
    const footer = within(byEmployee).getByRole("rowheader", { name: "Total do mês" }).closest("tr");
    expect(text(footer?.lastElementChild)).toBe("R$ 6.050,004,5 dias");
    expect(within(byEmployee).getByRole("link", { name: formatYearMonth(month) })).toHaveAttribute(
      "href",
      `/financeiro/pagamentos-a-funcionarios?periodo=personalizado&mes_de=${month}&mes_ate=${month}`,
    );

    const disclosure = within(byEmployee).getByRole("button", { name: "Mostrar os tipos de José da Silva" });
    await userEvent.click(disclosure);
    expect(disclosure).toHaveAttribute("aria-expanded", "true");
    expect(within(byEmployee).getByRole("rowheader", { name: "Hora extra" })).toBeInTheDocument();

    const byKind = screen.getByRole("table", { name: "Pagamentos por tipo e mês" });
    const kinds = within(byKind).getAllByRole("rowheader").map((cell) => cell.textContent);
    expect(kinds).toEqual(["Salário", "Diária", "Hora extra", "Total do mês"]);
    const daily = within(byKind).getByRole("rowheader", { name: "Diária" }).closest("tr");
    expect(text(daily?.lastElementChild)).toBe("R$ 450,004,5 dias");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("shows the empty state of the months", async () => {
    serveEmployeePaymentSummary(() => []);
    renderPage(<EmployeePaymentsSummaryPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum pagamento neste período" })).toBeInTheDocument();
  });

  it("is forbidden without employee_payment:read", async () => {
    renderPage(<EmployeePaymentsSummaryPage />, { membership: restrictedTo("finance_report:read") });
    await waitFor(() => expect(screen.queryByRole("table")).not.toBeInTheDocument());
  });
});
