import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { addMonths, currentMonthInBrasilia } from "@/lib/month";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { aPartner } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  aCard, ACCOUNT_ID, EXPENSE_ID, aCategory, anAccount } from "../test/factories";
import {
  DAY_LABORER_ID,
  EMPLOYEE_ID,
  EMPLOYEE_PAYMENT_ID,
  aDailyWage,
  anEmployeePayment,
  serveEmployeePayments,
  serveEmploymentKind,
} from "../test/employee-payments";
import { renderPage, serveAccounts, serveCategories, servePartners } from "../test/helpers";
import { EmployeePaymentFormPage } from "./employee-payment-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const jose = aPartner({ id: EMPLOYEE_ID, name: "José da Silva", types: ["employee"] });
const antonio = aPartner({ id: DAY_LABORER_ID, name: "Antônio Lima", types: ["employee"] });

function setup(reply: () => Response | Promise<Response> | null = () => null) {
  sessionStorage.clear();
  servePartners([jose, antonio]);
  serveCategories([aCategory({ name: "Salários" })]);
  serveAccounts([anAccount(), aCard({ has_bills: true })]);
  serveEmployeePayments(() => []);
  serveEmploymentKind((id) => (id === DAY_LABORER_ID ? "day_laborer" : "registered"));
  const bodies: unknown[] = [];
  server.use(
    http.post("/employee-payments", async ({ request, response }) => {
      const body = await request.json();
      bodies.push(body);
      const custom = await reply();
      if (custom) return custom;
      return response(201).json({
        data: body.kind === "daily_wage" ? aDailyWage() : anEmployeePayment(),
        salary_duplicate: null,
      });
    }),
  );
  return bodies;
}

async function choose(field: string, option: string) {
  await userEvent.click(await screen.findByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

describe("EmployeePaymentFormPage", () => {
  beforeEach(() => resetNavigation());

  it("asks for the employee and the amount before going on", async () => {
    setup();
    renderPage(<EmployeePaymentFormPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Escolha o funcionário.")).toBeInTheDocument();
    expect(screen.getByText("Informe um valor maior que zero.")).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("registers a salary to pay, described as its conta will be", async () => {
    const bodies = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<EmployeePaymentFormPage />);
    await choose("Funcionário", "José da Silva");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Salário"));
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "250000");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    await screen.findByRole("radio", { name: "A pagar" });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Salários"));
    const month = addMonths(currentMonthInBrasilia(), -1);
    const [year, monthNumber] = month.split("-");
    expect(plain(screen.getByText(/^A conta a pagar será descrita/, { ignore: "[role=status]" }))).toMatch(
      new RegExp(`^A conta a pagar será descrita como “Salário ${monthNumber}/${year}” e vence em \\d{2}/\\d{2}/\\d{4}\\. Quem vê Contas a pagar vê este pagamento\\.$`),
    );
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/financeiro/pagamentos-a-funcionarios/${EMPLOYEE_PAYMENT_ID}`));
    expect(success).toHaveBeenCalledWith("Pagamento registrado.");
    expect(bodies).toEqual([
      {
        employee_id: EMPLOYEE_ID,
        kind: "salary",
        reference_month: month,
        amount: 250_000,
        category_id: EXPENSE_ID,
        due_on: todayInBrasilia(),
      },
    ]);
  });

  it("still offers the payroll categories to who may not see the pay (#158)", async () => {
    setup();
    serveCategories([aCategory({ name: "Salários", is_payroll: true })]);
    renderPage(<EmployeePaymentFormPage />, {
      membership: restrictedTo(
        "employee_payment:create",
        "partner:read",
        "account:read",
        "category:read",
        "title:read",
        "title_without_salary:read",
      ),
    });
    await choose("Funcionário", "José da Silva");
    await choose("Tipo", "Salário");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "250000");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    await choose("Categoria", "Salários");
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Salários");
  });

  it("proposes Diária for a diarista and sends the days of a payment already made", async () => {
    const bodies = setup();
    renderPage(<EmployeePaymentFormPage />);
    await choose("Funcionário", "Antônio Lima");
    expect(await screen.findByText("Sugerido: Antônio é diarista.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Diária");
    const days = screen.getByRole("textbox", { name: "Dias pagos" });
    await userEvent.type(days, "4,3");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "45000");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Use dias inteiros ou meios dias, como 4 ou 4,5.")).toBeInTheDocument();
    await userEvent.clear(days);
    await userEvent.type(days, "4");
    await userEvent.click(screen.getByRole("button", { name: "Mais meio dia" }));
    expect(days).toHaveValue("4,5");
    expect(plain(screen.getByText(/por dia$/))).toBe("R$ 100,00 por dia");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    await userEvent.click(await screen.findByRole("radio", { name: "Já foi pago" }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Pago com a conta" })).toHaveTextContent("Sicredi Principal"));
    expect(plain(screen.getByText(/^A conta a pagar nasce já paga/, { ignore: "[role=status]" }))).toMatch(/saem R\$ 450,00 da conta/);
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      employee_id: DAY_LABORER_ID,
      kind: "daily_wage",
      days: 4.5,
      amount: 45_000,
      paid_from: { account_id: ACCOUNT_ID, settled_on: todayInBrasilia() },
    });
    expect(bodies[0]).not.toHaveProperty("due_on");
  });

  it("keeps the payment date at today when the due date is changed", async () => {
    setup();
    renderPage(<EmployeePaymentFormPage />);
    await choose("Funcionário", "Antônio Lima");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "45000");
    await userEvent.type(screen.getByRole("textbox", { name: "Dias pagos" }), "4");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    const due = await screen.findByRole("textbox", { name: "Vencimento" });
    await userEvent.clear(due);
    await userEvent.type(due, "01/01/2031");
    await userEvent.click(screen.getByRole("radio", { name: "Já foi pago" }));
    const [year, month, day] = todayInBrasilia().split("-");
    expect(await screen.findByRole("textbox", { name: "Data do pagamento" })).toHaveValue(`${day}/${month}/${year}`);
  });

  it("puts partner_not_employee under the employee, back on the first step", async () => {
    setup(() =>
      Response.json(
        {
          error: {
            code: "partner_not_employee",
            message: "Esta pessoa não está cadastrada como funcionário.",
            field: "employee_id",
          },
        },
        { status: 422 },
      ),
    );
    renderPage(<EmployeePaymentFormPage />);
    await choose("Funcionário", "José da Silva");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "1000");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Registrar pagamento" }));
    expect(await screen.findByText("Esta pessoa não está cadastrada como funcionário.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Funcionário" })).toBeInTheDocument();
  });

  it("is forbidden without employee_payment:create", () => {
    renderPage(<EmployeePaymentFormPage />, { membership: restrictedTo("employee_payment:read") });
    expect(screen.queryByRole("button", { name: "Continuar" })).not.toBeInTheDocument();
  });
});
