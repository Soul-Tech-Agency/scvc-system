import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aPartner } from "@/test/factories";
import { resetNavigation } from "@/test/navigation";

import { aCategory, anAccount } from "../test/factories";
import { EMPLOYEE_ID, anEmployeePayment, serveEmployeePayments, serveEmploymentKind } from "../test/employee-payments";
import { lastQuery, renderPage, serveAccounts, serveCategories, servePartners } from "../test/helpers";
import { EmployeePaymentFormPage } from "./employee-payment-form";
import { EmployeePaymentsPage } from "./employee-payments-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const launched = anEmployeePayment({ origin: "scheduled_salary" });

describe("employee payments, scheduled salary origin", () => {
  beforeEach(() => resetNavigation());

  it("marks automatically launched payments and filters by origin", async () => {
    const payments = serveEmployeePayments((query) => (query.get("origin") === "manual" ? [] : [launched]));
    renderPage(<EmployeePaymentsPage />);
    const table = await screen.findByRole("table", { name: "Lista de pagamentos a funcionários" });
    expect(within(table).getByText("Lançado automaticamente")).toBeInTheDocument();

    await userEvent.click(await screen.findByRole("combobox", { name: "Origem: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Manual" }));
    await waitFor(() => expect(lastQuery(payments).get("origin")).toBe("manual"));
  });

  it("warns when the system already launched the salary of the month (AC-14)", async () => {
    sessionStorage.clear();
    servePartners([aPartner({ id: EMPLOYEE_ID, name: "José da Silva", types: ["employee"] })]);
    serveCategories([aCategory({ name: "Salários" })]);
    serveAccounts([anAccount()]);
    serveEmploymentKind(() => "registered");
    const payments = serveEmployeePayments((query) => (query.get("origin") === "scheduled_salary" ? [launched] : []));
    renderPage(<EmployeePaymentFormPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Funcionário" }));
    await userEvent.click(await screen.findByRole("option", { name: /^José da Silva/ }));
    expect(
      await screen.findByText(/^Já existe um salário lançado automaticamente para \d{2}\/\d{4}\. Ao registrar este pagamento, ele será cancelado\.$/),
    ).toBeInTheDocument();
    const launchedReads = payments.queries.filter((query) => query.get("origin") === "scheduled_salary");
    expect(launchedReads.at(-1)?.get("kind")).toBe("salary");
  });
});
