import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  EMPLOYEE_ID,
  EMPLOYEE_PAYMENT_ID,
  aDailyWage,
  anEmployeePayment,
  serveEmployeePayment,
  serveEmployeePayments,
} from "../test/employee-payments";
import { lastQuery, renderPage } from "../test/helpers";
import { EmployeePaymentPage } from "./employee-payment-page";
import { EmployeePaymentsPage } from "./employee-payments-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const SETTLED = { code: "title_has_settlements", message: "A conta já tem baixas. Estorne as baixas antes.", field: null };
const ALREADY = { code: "invalid", message: "Este pagamento já foi cancelado.", field: "status" };

function plain(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

function cancelReplies(error: typeof SETTLED | typeof ALREADY) {
  server.use(http.post("/employee-payments/{id}/cancel", ({ response }) => response(422).json({ error })));
}

async function openCancelFromList() {
  await userEvent.click(await screen.findByRole("button", { name: "Ações do pagamento de Salário de José da Silva" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Cancelar pagamento" }));
  return screen.findByRole("alertdialog", { name: "Cancelar o pagamento de Salário de José da Silva?" });
}

describe("EmployeePaymentsPage QA", () => {
  it("has no serious axe violations with the cancel dialog open and after its refusal", async () => {
    serveEmployeePayments(() => [anEmployeePayment()]);
    cancelReplies(SETTLED);
    renderPage(<EmployeePaymentsPage />);
    const dialog = await openCancelFromList();
    expect(dialog).toHaveTextContent(
      "O pagamento fica como Cancelado e a conta a pagar dele é removida. Se o mês estiver fechado, o dono precisa reabrir antes. Depois, se a conta já tem baixa, estorne a baixa e cancele o pagamento.",
    );
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pagamento" }));
    await within(dialog).findByText(SETTLED.message);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("sends who can't reverse a baixa to who can, before canceling", async () => {
    serveEmployeePayments(() => [anEmployeePayment()]);
    renderPage(<EmployeePaymentsPage />, {
      membership: restrictedTo("employee_payment:read", "employee_payment:delete"),
    });
    expect(await openCancelFromList()).toHaveTextContent(
      "Depois, se a conta já tem baixa, peça a quem pode estornar a baixa e cancele o pagamento.",
    );
  });

  it("returns focus to the row menu when the dialog is dismissed", async () => {
    serveEmployeePayments(() => [anEmployeePayment()]);
    renderPage(<EmployeePaymentsPage />);
    const dialog = await openCancelFromList();
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(document.activeElement).toHaveAccessibleName("Ações do pagamento de Salário de José da Silva");
  });

  it("says a payment was already canceled and reads the list again", async () => {
    const payments = serveEmployeePayments(() => [anEmployeePayment()]);
    cancelReplies(ALREADY);
    const info = vi.spyOn(notify, "info");
    renderPage(<EmployeePaymentsPage />);
    const dialog = await openCancelFromList();
    const reads = payments.queries.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pagamento" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith("Esse pagamento já tinha sido cancelado."));
    await waitFor(() => expect(payments.queries.length).toBeGreaterThan(reads));
  });

  it("titles a Diária's cancel dialog by its month", async () => {
    serveEmployeePayments(() => [aDailyWage({ title_status: "open", title_has_settlements: false })]);
    renderPage(<EmployeePaymentsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do pagamento de Diária de Antônio Lima" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Cancelar pagamento" }));
    expect(await screen.findByRole("alertdialog", { name: "Cancelar as diárias de 09/2026 de Antônio Lima?" })).toBeInTheDocument();
  });

  it("marks an overdue payment Vencida with the conta's current due date", async () => {
    serveEmployeePayments(() => [anEmployeePayment({ title_overdue: true, title_next_due_on: "2026-10-20" })]);
    renderPage(<EmployeePaymentsPage />);
    const table = await screen.findByRole("table", { name: "Lista de pagamentos a funcionários" });
    expect(within(table).getAllByText("Vencida").length).toBeGreaterThan(0);
    expect(within(table).getAllByText((_, node) => plain(node) === "vence em 20/10/2026").length).toBeGreaterThan(0);
  });

  it("names a removed employee and links the employee only with employee:read", async () => {
    serveEmployeePayments(() => [anEmployeePayment({ employee_name: null })]);
    renderPage(<EmployeePaymentsPage />, { membership: restrictedTo("employee_payment:read", "partner:read") });
    const table = await screen.findByRole("table", { name: "Lista de pagamentos a funcionários" });
    expect(within(table).getByRole("link", { name: "Funcionário removido" })).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Ações do pagamento de Salário de Funcionário removido" })[0]!);
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: "Ver funcionário" })).not.toBeInTheDocument();
  });

  it("links Ver funcionário to the staff list of that partner", async () => {
    serveEmployeePayments(() => [anEmployeePayment()]);
    renderPage(<EmployeePaymentsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do pagamento de Salário de José da Silva" }));
    expect(await screen.findByRole("menuitem", { name: "Ver funcionário" })).toHaveAttribute(
      "href",
      `/funcionarios?parceiro=${EMPLOYEE_ID}&situacao=all`,
    );
  });

  it("hides the total line when the situation is Cancelados", async () => {
    const payments = serveEmployeePayments(() => [anEmployeePayment({ status: "canceled", title_status: null })]);
    renderPage(<EmployeePaymentsPage />, { searchParams: "?situacao=canceled" });
    await screen.findByRole("table", { name: "Lista de pagamentos a funcionários" });
    await waitFor(() => expect(lastQuery(payments).get("status")).toBe("canceled"));
    expect(screen.queryByText(/^Total no filtro/)).not.toBeInTheDocument();
  });

  it("replaces the employee filter without partner:read and keeps the others", async () => {
    serveEmployeePayments(() => [anEmployeePayment()]);
    renderPage(<EmployeePaymentsPage />, { membership: restrictedTo("employee_payment:read") });
    expect(await screen.findByText("Você não tem permissão para ver os parceiros.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Tipo: Todos" })).toBeInTheDocument();
  });
});

describe("EmployeePaymentPage QA", () => {
  it("says an overdue conta venceu, with the warning block", async () => {
    serveEmployeePayment(() => anEmployeePayment({ title_overdue: true, title_next_due_on: "2026-10-20" }));
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(
      await screen.findByText((_, node) => node?.tagName === "P" && plain(node) === "R$ 2.500,00 a pagar a José da Silva, venceu em 20/10/2026."),
    ).toBeInTheDocument();
  });

  it("warns about a baixa and has no serious axe violations with the cancel dialog open", async () => {
    serveEmployeePayment(() => anEmployeePayment({ title_status: "partial", title_has_settlements: true, open_amount: 100_000 }));
    cancelReplies(SETTLED);
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByText(/^A conta a pagar tem baixa\. Se o mês estiver fechado/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar pagamento" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Cancelar o pagamento de Salário de José da Silva?" });
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pagamento" }));
    expect(await within(dialog).findByText(SETTLED.message)).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Fechar" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("shows a canceled payment without its conta and with nothing to fix", async () => {
    serveEmployeePayment(() => anEmployeePayment({ status: "canceled", title_status: null, title_id: null }));
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByText("Este pagamento foi cancelado e não gera conta a pagar.")).toBeInTheDocument();
    expect(screen.getByText("Nada a corrigir: este pagamento não vale.")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "A conta a pagar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cancelar pagamento" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("titles a removed person's payment", async () => {
    serveEmployeePayment(() => anEmployeePayment({ employee_name: null }));
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Pagamento a uma pessoa removida" })).toBeInTheDocument();
    expect(screen.getByText("Pessoa removida", { selector: "dd *, dd" })).toBeInTheDocument();
  });

  it("moves focus to the status heading after canceling", async () => {
    let canceled = false;
    serveEmployeePayment(() =>
      canceled ? anEmployeePayment({ status: "canceled", title_status: null, title_id: null }) : anEmployeePayment(),
    );
    server.use(
      http.post("/employee-payments/{id}/cancel", ({ response }) => {
        canceled = true;
        return response(200).json({ data: anEmployeePayment({ status: "canceled" }) });
      }),
    );
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar pagamento" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pagamento" }));
    await waitFor(() => expect(document.activeElement).toHaveAccessibleName(/Cancelado/));
  });
});
