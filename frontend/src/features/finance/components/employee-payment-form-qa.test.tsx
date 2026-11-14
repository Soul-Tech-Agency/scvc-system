import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { currentMonthInBrasilia } from "@/lib/month";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aPartner } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aCategory, anAccount } from "../test/factories";
import {
  DAY_LABORER_ID,
  EMPLOYEE_ID,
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
  serveAccounts([anAccount()]);
  serveEmployeePayments(() => []);
  serveEmploymentKind((id) => (id === DAY_LABORER_ID ? "day_laborer" : "registered"));
  const bodies: Record<string, unknown>[] = [];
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
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option.replace(/[()]/g, "\\$&")}`) }));
}

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

function monthText(): string {
  const [year, month] = currentMonthInBrasilia().split("-");
  return `${month}/${year}`;
}

async function fillSalary(amount = "250000") {
  await choose("Funcionário", "José da Silva");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Salário"));
  await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), amount);
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await screen.findByRole("radio", { name: "A pagar" });
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Salários"));
}

describe("EmployeePaymentFormPage QA", () => {
  beforeEach(() => resetNavigation());

  it("Registrar e adicionar outro keeps the type, month, payment and category and clears the rest", async () => {
    const bodies = setup();
    renderPage(<EmployeePaymentFormPage />);
    await choose("Funcionário", "José da Silva");
    await choose("Tipo", "Hora extra");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "60000");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Já foi pago" }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Pago com a conta" })).toHaveTextContent("Sicredi Principal"));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Salários"));
    await userEvent.type(screen.getByRole("textbox", { name: /Observações/ }), "pago no balcão");
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outro" })[0]!);

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(router.push).not.toHaveBeenCalled();
    expect(await screen.findByText(/Pagamento registrado\. Formulário limpo\./)).toBeInTheDocument();
    const employee = await screen.findByRole("combobox", { name: "Funcionário" });
    expect(employee).not.toHaveTextContent("José da Silva");
    expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Hora extra");
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("");
    expect(screen.getByRole("textbox", { name: /^Mês de referência/ })).toHaveValue(monthText());

    await choose("Funcionário", "Antônio Lima");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "30000");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByRole("radio", { name: "Já foi pago" })).toBeChecked();
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Salários");
    expect(screen.getByRole("textbox", { name: /Observações/ })).toHaveValue("");
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toMatchObject({ employee_id: DAY_LABORER_ID, kind: "overtime", amount: 30_000 });
    expect(bodies[1]).toHaveProperty("paid_from");
    expect(bodies[1]).not.toHaveProperty("notes");
  });

  it("describes a Diária's conta with its days", async () => {
    setup();
    renderPage(<EmployeePaymentFormPage />);
    await choose("Funcionário", "Antônio Lima");
    expect(await screen.findByText("Sugerido: Antônio é diarista.")).toBeInTheDocument();
    expect(screen.getByText("O mês dos dias pagos. Dias de dois meses são dois pagamentos.")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Dias pagos" }), "4,5");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "45000");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await screen.findByRole("radio", { name: "A pagar" });
    expect(plain(screen.getByText(/^A conta a pagar será descrita/, { ignore: "[role=status]" }))).toContain(
      `«Diárias ${monthText()} (4,5 dias)»`,
    );
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it.each([
    ["", "Informe os dias pagos."],
    ["0", "Use de 0,5 a 31 dias."],
    ["31,5", "Use de 0,5 a 31 dias."],
    ["4,3", "Use dias inteiros ou meios dias, como 4 ou 4,5."],
  ])("refuses %j days with its message", async (days, message) => {
    setup();
    renderPage(<EmployeePaymentFormPage />);
    await choose("Funcionário", "Antônio Lima");
    const input = await screen.findByRole("textbox", { name: "Dias pagos" });
    if (days) await userEvent.type(input, days);
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "45000");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(input).toHaveAttribute("aria-invalid", "true");
  });

  it("steps the days by half a day within 0,5 and 31", async () => {
    setup();
    renderPage(<EmployeePaymentFormPage />);
    await choose("Funcionário", "Antônio Lima");
    const input = await screen.findByRole("textbox", { name: "Dias pagos" });
    const less = screen.getByRole("button", { name: "Menos meio dia" });
    const more = screen.getByRole("button", { name: "Mais meio dia" });
    expect(less).toBeDisabled();
    await userEvent.click(more);
    expect(input).toHaveValue("0,5");
    await userEvent.clear(input);
    await userEvent.type(input, "31");
    expect(more).toBeDisabled();
    await userEvent.click(less);
    expect(input).toHaveValue("30,5");
  });

  it("keeps the type the clerk chose when the employee is a diarista", async () => {
    setup();
    renderPage(<EmployeePaymentFormPage />);
    await choose("Tipo", "Prêmio");
    await choose("Funcionário", "Antônio Lima");
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Prêmio");
    expect(screen.queryByText("Sugerido: Antônio é diarista.")).not.toBeInTheDocument();
  });

  it("proposes Salário and asks nothing without employee:read", async () => {
    setup();
    const employees = vi.fn();
    server.use(
      http.get("/employees", () => {
        employees();
        return HttpResponse.error();
      }),
    );
    renderPage(<EmployeePaymentFormPage />, {
      membership: restrictedTo("employee_payment:create", "partner:read", "category:read", "account:read"),
    });
    await choose("Funcionário", "Antônio Lima");
    expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Salário");
    expect(screen.queryByRole("textbox", { name: "Dias pagos" })).not.toBeInTheDocument();
    expect(employees).not.toHaveBeenCalled();
  });

  it("explains the vale under the type", async () => {
    setup();
    renderPage(<EmployeePaymentFormPage />);
    await choose("Tipo", "Adiantamento (vale)");
    const help = await screen.findByText(/^Cada vale é um pagamento\./);
    expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveAttribute(
      "aria-describedby",
      expect.stringContaining(help.id),
    );
  });

  it("puts category_kind_mismatch under the category with the expense hint", async () => {
    setup(() =>
      Response.json(
        { error: { code: "category_kind_mismatch", message: "A categoria não é do tipo certo.", field: "category_id" } },
        { status: 422 },
      ),
    );
    renderPage(<EmployeePaymentFormPage />);
    await fillSalary();
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    expect(await screen.findByText("A categoria não é do tipo certo.")).toBeInTheDocument();
    expect(screen.getByText("Escolha uma categoria de despesa.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveAttribute("aria-invalid", "true");
  });

  it("puts an invalid amount back on the first step", async () => {
    setup(() =>
      Response.json(
        { error: { code: "invalid", message: "Informe um valor maior que zero.", field: "amount" } },
        { status: 422 },
      ),
    );
    renderPage(<EmployeePaymentFormPage />);
    await fillSalary();
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    const amount = await screen.findByRole("textbox", { name: "Valor" });
    await waitFor(() => expect(amount).toHaveAttribute("aria-invalid", "true"));
  });

  it("shows a not_found as an alert on the second step", async () => {
    setup(() =>
      Response.json({ error: { code: "not_found", message: "Registro não encontrado.", field: null } }, { status: 404 }),
    );
    renderPage(<EmployeePaymentFormPage />);
    await fillSalary();
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    await waitFor(() =>
      expect(screen.getAllByRole("alert").some((alert) => alert.textContent?.includes("Registro não encontrado."))).toBe(true),
    );
    expect(screen.getByRole("radio", { name: "A pagar" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("keeps what was typed on a network failure", async () => {
    setup(() => HttpResponse.error() as unknown as Response);
    const error = vi.spyOn(notify, "error");
    renderPage(<EmployeePaymentFormPage />);
    await fillSalary();
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo."),
    );
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Salários");
    expect(screen.getByRole("button", { name: "Registrar pagamento" })).toBeEnabled();
  });

  it("has no serious axe violations on the second step of a payment already made", async () => {
    setup();
    renderPage(<EmployeePaymentFormPage />);
    await fillSalary();
    await userEvent.click(screen.getByRole("radio", { name: "Já foi pago" }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Pago com a conta" })).toHaveTextContent("Sicredi Principal"));
    expect(screen.getByRole("textbox", { name: "Data do pagamento" })).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Vencimento" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("disables recording with an info alert without category:read", async () => {
    setup();
    renderPage(<EmployeePaymentFormPage />, {
      membership: restrictedTo("employee_payment:create", "partner:read", "account:read"),
    });
    expect(await screen.findByText("Você não tem permissão para ver as categorias.")).toBeInTheDocument();
  });
});
