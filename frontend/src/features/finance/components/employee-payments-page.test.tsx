import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { currentMonthInBrasilia, addMonths } from "@/lib/month";
import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { seriousAxeViolations } from "@/test/axe";
import { restrictedTo } from "@/test/render";

import { TITLE_ID } from "../test/factories";
import { EMPLOYEE_PAYMENT_ID, aDailyWage, anEmployeePayment, serveEmployeePayments } from "../test/employee-payments";
import { lastQuery, renderPage } from "../test/helpers";
import { EmployeePaymentsPage } from "./employee-payments-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/\u00a0/g, " ");
}

describe("EmployeePaymentsPage", () => {
  it("lists the registered payments of the last 3 months with the total of the filter", async () => {
    const payments = serveEmployeePayments(() => [anEmployeePayment(), aDailyWage()]);
    renderPage(<EmployeePaymentsPage />);

    const table = await screen.findByRole("table", { name: "Lista de pagamentos a funcionários" });
    expect(within(table).getByRole("link", { name: "José da Silva" })).toHaveAttribute(
      "href",
      `/financeiro/pagamentos-a-funcionarios/${EMPLOYEE_PAYMENT_ID}`,
    );
    expect(within(table).getAllByText("Diária · 4,5 dias").length).toBeGreaterThan(0);
    expect(within(table).getAllByText((_, node) => node?.textContent?.replace(/\u00a0/g, " ") === "R$ 100,00 / dia").length).toBeGreaterThan(0);
    expect(within(table).getAllByText("Em aberto").length).toBeGreaterThan(0);
    expect(within(table).getAllByText("Paga").length).toBeGreaterThan(0);
    expect(plain(screen.getByText(/^Total no filtro/))).toBe("Total no filtro: R$ 2.950,00 (nos 2 pagamentos registrados)");
    const month = currentMonthInBrasilia();
    expect(lastQuery(payments).get("from_month")).toBe(addMonths(month, -2));
    expect(lastQuery(payments).get("to_month")).toBe(month);
    expect(lastQuery(payments).get("status")).toBe("registered");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("filters by type and offers to clear when nothing matches", async () => {
    const payments = serveEmployeePayments((query) => (query.get("kind") === "bonus" ? [] : [anEmployeePayment()]));
    renderPage(<EmployeePaymentsPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Tipo: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "Prêmio" }));
    await waitFor(() => expect(lastQuery(payments).get("kind")).toBe("bonus"));
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
  });

  it("reads every situation and every month when asked, as the employee's page does", async () => {
    const payments = serveEmployeePayments(() => [anEmployeePayment({ status: "canceled", title_status: null })]);
    renderPage(<EmployeePaymentsPage />, { searchParams: "?funcionario=x&periodo=todos&situacao=todas" });
    expect(await screen.findAllByText("Cancelado")).not.toHaveLength(0);
    expect(lastQuery(payments).get("employee_id")).toBe("x");
    expect(lastQuery(payments).has("status")).toBe(false);
    expect(lastQuery(payments).has("from_month")).toBe(false);
  });

  it("shows the empty state of the period", async () => {
    serveEmployeePayments(() => []);
    renderPage(<EmployeePaymentsPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum pagamento neste período" })).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Registrar pagamento" }).length).toBeGreaterThan(0);
  });

  it("keeps the dialog open with the API's message when the conta has a baixa", async () => {
    serveEmployeePayments(() => [anEmployeePayment()]);
    server.use(
      http.post("/employee-payments/{id}/cancel", ({ response }) =>
        response(422).json({
          error: { code: "title_has_settlements", message: "A conta já tem baixas. Estorne as baixas antes.", field: null },
        }),
      ),
    );
    renderPage(<EmployeePaymentsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do pagamento de Salário de José da Silva" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Cancelar pagamento" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Cancelar o pagamento de Salário de José da Silva?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pagamento" }));
    expect(await within(dialog).findByText("A conta já tem baixas. Estorne as baixas antes.")).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Ver a conta a pagar" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Fechar" })).toBeInTheDocument();
  });

  it("cancels an unpaid payment", async () => {
    const success = vi.spyOn(notify, "success");
    serveEmployeePayments(() => [anEmployeePayment()]);
    server.use(
      http.post("/employee-payments/{id}/cancel", ({ response }) =>
        response(200).json({ data: anEmployeePayment({ status: "canceled" }) }),
      ),
    );
    renderPage(<EmployeePaymentsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do pagamento de Salário de José da Silva" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Cancelar pagamento" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pagamento" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Pagamento cancelado."));
  });

  it("hides recording and canceling without the permissions", async () => {
    serveEmployeePayments(() => [anEmployeePayment()]);
    renderPage(<EmployeePaymentsPage />, { membership: restrictedTo("employee_payment:read") });
    await userEvent.click(await screen.findByRole("button", { name: "Ações do pagamento de Salário de José da Silva" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: "Cancelar pagamento" })).not.toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Ver conta a pagar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar pagamento" })).not.toBeInTheDocument();
  });

  it("is forbidden without employee_payment:read", () => {
    renderPage(<EmployeePaymentsPage />, { membership: restrictedTo("title:read") });
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });
});
