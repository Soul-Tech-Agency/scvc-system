import { onlineManager } from "@tanstack/react-query";
import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { DEFAULT_STALE_TIME, createQueryClient } from "@/lib/query-client";
import { seriousAxeViolations } from "@/test/axe";
import { aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { ALREADY_SAVED, LOST, REUSED, formAlert } from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import { scheduledSalaryQueryOptions, type MonthSalary } from "../api/employee-payments";
import { employeePaymentKeys } from "../api/keys";
import {
  EMPLOYEE_ID,
  EMPLOYEE_PAYMENT_ID,
  anEmployeePayment,
  serveEmployeePayments,
  serveEmploymentKind,
} from "../test/employee-payments";
import { ACCOUNT_ID, TITLE_ID, aCategory, aSettlement, anAccount } from "../test/factories";
import { renderPage, serveAccounts, serveCategories, servePartners } from "../test/helpers";
import { EmployeePaymentFormPage } from "./employee-payment-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const BILL = `/financeiro/contas-a-pagar/${TITLE_ID}`;
const PAYMENT = `/financeiro/pagamentos-a-funcionarios/${EMPLOYEE_PAYMENT_ID}`;
const OLD_WINDOW = "Cancelar o salário automático?";
const SMALLER = "O automático de R$ 3.000,00 será cancelado.";
const PAID_WINDOW = "Registrar outro salário de 12/2026?";
const PAID_PART =
  "O salário de 12/2026 já tem R$ 1.000,00 pagos e R$ 2.000,00 em aberto. Este pagamento seria mais um salário do mesmo mês.";
const PAID_IN_FULL =
  "O salário de 12/2026 já foi pago: R$ 3.000,00. Este pagamento seria mais um salário do mesmo mês.";
const PAID_NO_AMOUNTS = "O salário de 12/2026 já tem pagamento. Este pagamento seria mais um salário do mesmo mês.";
const CLERK = ["employee_payment:create", "partner:read", "category:read", "account:read"];

const hard = (text: string) => text.replaceAll("R$ ", "R$\u00a0");
const asksAbout = (open: string) =>
  hard(`O salário de 12/2026 tem ${open} em aberto. Este pagamento é uma parte dele?`);

function setup({
  amount = 300_000,
  open = amount,
  installments = 1,
}: { amount?: number; open?: number; installments?: number } = {}) {
  sessionStorage.clear();
  servePartners([aPartner({ id: EMPLOYEE_ID, name: "José da Silva", types: ["employee"] })]);
  serveCategories([aCategory({ name: "Salários" })]);
  serveAccounts([anAccount()]);
  serveEmploymentKind(() => "registered");
  const world = {
    open,
    loses: false,
    paidMessage: PAID_PART,
    refusal: null as (() => Response) | null,
    saved: new Map<string, string>(),
    settlements: [] as { key: string; body: components["schemas"]["RegisterSettlementBody"] }[],
    payments: [] as components["schemas"]["RegisterEmployeePaymentBody"][],
  };
  serveEmployeePayments((query) =>
    query.get("origin") === "scheduled_salary" && query.get("from_month") === "2026-12"
      ? [
          anEmployeePayment({
            origin: "scheduled_salary",
            reference_month: "2026-12",
            amount,
            open_amount: world.open,
            title_installments_count: installments,
          }),
        ]
      : [],
  );
  server.use(
    http.post("/settlements", async ({ request, response }) => {
      const body = await request.json();
      const key = String(request.headers.get("Idempotency-Key"));
      const text = JSON.stringify(body);
      world.settlements.push({ key, body });
      if (world.refusal) return response.untyped(world.refusal());
      const earlier = world.saved.get(key);
      if (earlier !== undefined && earlier !== text) {
        return response.untyped(Response.json(errorBody("idempotency_key_reused", REUSED), { status: 422 }));
      }
      world.saved.set(key, text);
      if (earlier === undefined) world.open -= body.amount;
      if (world.loses) return response.untyped(HttpResponse.error());
      return response.untyped(
        Response.json({ data: aSettlement({ amount: body.amount }) }, { status: earlier === undefined ? 201 : 200 }),
      );
    }),
    http.post("/employee-payments", async ({ request, response }) => {
      const body = await request.json();
      world.payments.push(body);
      const unpaid = world.open === amount;
      if (!unpaid && !body.confirm_smaller_salary) {
        return response(422).json(errorBody("salary_month_already_paid", world.paidMessage));
      }
      if (body.amount < amount && !body.confirm_smaller_salary) {
        return response(422).json(errorBody("salary_smaller_than_automatic", SMALLER));
      }
      const key = String(request.headers.get("Idempotency-Key"));
      const repeated = world.saved.has(key);
      world.saved.set(key, JSON.stringify(body));
      if (world.loses) return response.untyped(HttpResponse.error());
      const salary_duplicate = {
        reference_month: "2026-12",
        outcome: unpaid ? "canceled" : "warning",
        canceled_payment_ids: unpaid ? [EMPLOYEE_PAYMENT_ID] : [],
      };
      return response.untyped(
        Response.json({ data: anEmployeePayment(), salary_duplicate }, { status: repeated ? 200 : 201 }),
      );
    }),
  );
  return world;
}

async function toStepTwo(amount: string) {
  await userEvent.click(await screen.findByRole("combobox", { name: "Funcionário" }));
  await userEvent.click(await screen.findByRole("option", { name: /^José da Silva/ }));
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Salário"));
  await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), amount);
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Salários"));
}

async function fillPaid(amount: string) {
  await toStepTwo(amount);
  await userEvent.click(screen.getByRole("radio", { name: "Já foi pago" }));
  await waitFor(() =>
    expect(screen.getByRole("combobox", { name: "Pago com a conta" })).toHaveTextContent("Sicredi Principal"),
  );
}

const NO_VALE: MonthSalary = { will_launch: false, has_advances: false, left_amount: null, advances_amount: 0 };
const WHOLE_CONFIRM = "Registrar o salário inteiro de 12/2026?";
const LEFT = "O pagamento não foi registrado: você saiu da tela antes de o mês ser conferido.";

function serveMonthSalary(month: Partial<MonthSalary>) {
  server.use(
    http.get("/employee-payments/month-salary", ({ response }) =>
      response(200).json({ data: { ...NO_VALE, ...month } }),
    ),
  );
}

const submit = () => screen.getByRole("button", { name: "Registrar pagamento" });
const register = () => userEvent.click(submit());
const remark = () => screen.getByRole("textbox", { name: /^Observações/ });
const question = () => screen.findByRole("alertdialog", { name: /uma parte/ });
const choice = async (name: string) => within(await question()).findByRole("button", { name });
const answer = async (name: string) => userEvent.click(await choice(name));

describe("a part of the automatic salary (#174, slice 3)", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2027-01-05T15:00:00Z") });
  });
  afterEach(() => {
    onlineManager.setOnline(true);
    vi.useRealTimers();
  });

  it("counts in “É o salário inteiro” the vale that a salary typed by hand doesn't take (#183, AC-20)", async () => {
    setup();
    const salary = anEmployeePayment({
      origin: "scheduled_salary",
      reference_month: "2026-12",
      amount: 300_000,
      open_amount: 300_000,
    });
    const deduction = { month: "2026-12", amount: 40_000, paid: false };
    const vale = anEmployeePayment({
      id: "vale",
      kind: "advance",
      advance_carry: {
        deductions: [
          { ...deduction, salary_id: salary.id },
          { ...deduction, salary_id: "closed", month_closed: true },
          { salary_id: "november", month: "2026-11", amount: 70_000, paid: true },
        ],
        waiting_amount: 10_000,
        stopped_by_month: null,
      },
    });
    serveEmployeePayments(
      (query) => {
        if (query.get("kind") === "advance") return [vale];
        return query.get("from_month") === "2026-12" ? [salary] : [];
      },
      undefined,
      (query) => (query.get("kind") === "advance" ? 10_000 : 0),
    );
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("100000");
    await register();

    await waitFor(async () =>
      expect(await choice("É o salário inteiro")).toHaveAccessibleDescription(
        hard(
          "O salário lançado automaticamente, de R$ 3.000,00, será cancelado e R$ 2.000,00 deixam de aparecer em Contas a pagar. Há R$ 500,00 de vale a descontar, que não sai de um salário lançado à mão. Digite o valor já sem ele.",
        ),
      ),
    );
    expect(await choice("É uma parte")).toHaveAccessibleDescription(hard("Faltarão R$ 2.000,00."));
  });

  it("asks before sending anything and says what each answer does", async () => {
    const world = setup();
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("100000");
    await register();

    const dialog = await question();
    expect(dialog).toHaveAccessibleName(asksAbout("R$ 3.000,00"));
    expect(dialog).toHaveAccessibleDescription(
      "Depois de pago em parte, o salário não muda mais: vale e aumento são acertados à mão.",
    );
    expect(await choice("É uma parte")).toHaveAccessibleDescription(hard("Faltarão R$ 2.000,00."));
    expect(await choice("É o salário inteiro")).toHaveAccessibleDescription(
      hard(
        "O salário lançado automaticamente, de R$ 3.000,00, será cancelado e R$ 2.000,00 deixam de aparecer em Contas a pagar.",
      ),
    );
    await waitFor(async () => expect(await choice("Voltar")).toHaveFocus());
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    expect(world.settlements).toEqual([]);
    expect(world.payments).toEqual([]);
  });

  it.each([
    ["what is left", 0, "Baixa feita. Faltam R$ 2.000,00 do salário de 12/2026."],
    ["what is left after somebody else's baixa too", 50_000, "Baixa feita. Faltam R$ 1.500,00 do salário de 12/2026."],
    ["that nothing is left", 200_000, "Baixa feita. O salário de 12/2026 está pago."],
  ])("gives a part as one baixa on the salary's bill and says %s", async (_, elsewhere, text) => {
    const world = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("100000");
    await register();
    await question();
    world.open -= elsewhere;
    await answer("É uma parte");

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(BILL));
    expect(success.mock.calls).toEqual([[hard(text)]]);
    expect(world.payments).toEqual([]);
    expect(world.settlements.map(({ body }) => body)).toEqual([
      {
        title_id: TITLE_ID,
        installment_number: 1,
        account_id: ACCOUNT_ID,
        amount: 100_000,
        interest: 0,
        discount: 0,
        settled_on: "2027-01-05",
      },
    ]);
  });

  it("registers the whole salary, confirming only after the refusal and without the old window", async () => {
    const world = setup();
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("100000");
    await register();
    await answer("É o salário inteiro");

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(world.payments).toHaveLength(2);
    expect(world.payments[0]).not.toHaveProperty("confirm_smaller_salary");
    expect(world.payments[1]).toEqual({ ...world.payments[0], confirm_smaller_salary: true });
    expect(world.settlements).toEqual([]);
  });

  it("offers another payment when the salary is partly paid", async () => {
    const world = setup({ open: 200_000 });
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("200000");
    await register();

    expect(await question()).toHaveAccessibleName(asksAbout("R$ 2.000,00"));
    expect(await choice("É uma parte")).toHaveAccessibleDescription("O salário fica pago por inteiro.");
    expect(await choice("É outro pagamento")).toHaveAccessibleDescription(
      hard("O salário de 12/2026 passa a ter R$ 2.000,00 a mais do que os R$ 3.000,00 já lançados."),
    );
    await answer("É outro pagamento");
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(world.payments).toHaveLength(2);
    expect(world.payments[0]).not.toHaveProperty("confirm_smaller_salary");
    expect(world.payments[1]).toEqual({ ...world.payments[0], confirm_smaller_salary: true });
    expect(world.settlements).toEqual([]);
  });

  it.each([
    ["canceling a salary whose baixa was undone", 200_000, 300_000, "É outro pagamento", OLD_WINDOW, SMALLER],
    ["one more salary of a month that somebody paid", 300_000, 200_000, "É o salário inteiro", PAID_WINDOW, PAID_PART],
  ])("still asks before %s while the question was open", async (_, open, now, chosen, name, message) => {
    const world = setup({ open });
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("200000");
    await register();
    await question();
    world.open = now;
    await answer(chosen);

    expect(await screen.findByRole("alertdialog", { name })).toHaveTextContent(message);
    expect(world.payments).toHaveLength(1);
  });

  it.each([
    ["paid in part, for a value above what is left", 200_000, "250000", PAID_PART],
    ["paid in full", 0, "300000", PAID_IN_FULL],
  ])("asks before one more salary of a month %s, and saves it only with the yes", async (_, open, amount, message) => {
    const world = setup({ open });
    world.paidMessage = message;
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid(amount);
    await register();

    const dialog = await screen.findByRole("alertdialog", { name: PAID_WINDOW });
    expect(dialog).toHaveAccessibleDescription(message);
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus());
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    expect(world.payments).toHaveLength(1);

    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar assim mesmo" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(world.payments).toHaveLength(2);
    expect(world.payments[0]).not.toHaveProperty("confirm_smaller_salary");
    expect(world.payments[1]).toEqual({ ...world.payments[0], confirm_smaller_salary: true });
    expect(world.settlements).toEqual([]);
  });

  it("saves nothing on “Voltar”, keeps what was typed and asks again on the next save", async () => {
    const world = setup({ open: 200_000 });
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("250000");
    await userEvent.type(remark(), "Gratificação combinada");
    await register();
    const dialog = await screen.findByRole("alertdialog", { name: PAID_WINDOW });
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));

    await waitFor(() => expect(formAlert()).toHaveTextContent(PAID_PART));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(remark()).toHaveValue("Gratificação combinada");
    expect(router.push).not.toHaveBeenCalled();

    await register();
    expect(await screen.findByRole("alertdialog", { name: PAID_WINDOW })).toBeInTheDocument();
    expect(world.payments).toHaveLength(2);
    expect(world.payments[1]).toEqual(world.payments[0]);
    expect(world.payments[1]).not.toHaveProperty("confirm_smaller_salary");
  });

  it("asks who can't see the pay without any amount", async () => {
    const world = setup({ open: 200_000 });
    world.paidMessage = PAID_NO_AMOUNTS;
    renderPage(<EmployeePaymentFormPage />, { membership: restrictedTo(...CLERK, "settlement:create") });
    await fillPaid("100000");
    await register();
    await answer("É o salário inteiro");

    const dialog = await screen.findByRole("alertdialog", { name: PAID_WINDOW });
    expect(dialog).toHaveAccessibleDescription(PAID_NO_AMOUNTS);
    expect(dialog).not.toHaveTextContent("R$");
    expect(world.payments).toHaveLength(1);
  });

  it("sends the confirmed salary again, without asking twice, when the answer was lost", async () => {
    const world = setup({ open: 200_000 });
    const info = vi.spyOn(notify, "info");
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("250000");
    await register();
    const dialog = await screen.findByRole("alertdialog", { name: PAID_WINDOW });
    world.loses = true;
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar assim mesmo" }));
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    world.loses = false;
    await register();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/pagamentos-a-funcionarios"));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(world.payments).toHaveLength(3);
    expect(world.payments[1]).toHaveProperty("confirm_smaller_salary", true);
    expect(world.payments[2]).toEqual(world.payments[1]);
    expect(world.saved.size).toBe(1);
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
  });

  it.each([
    ["with the way to the bill", undefined, true],
    ["without it to who can't open the bill", restrictedTo(...CLERK, "employee_payment:read", "settlement:create"), false],
  ])("has no part for a salary still to pay, %s", async (_, membership, linked) => {
    const world = setup();
    renderPage(<EmployeePaymentFormPage />, { membership });
    await toStepTwo("100000");
    await register();

    const dialog = await question();
    expect(dialog).toHaveTextContent(
      "Dê baixa só do valor pago na conta do salário. O resto continua em aberto.",
    );
    expect(within(dialog).queryByRole("button", { name: "É uma parte" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "É o salário inteiro" })).toBeInTheDocument();
    expect(within(dialog).queryAllByRole("link").map((link) => link.getAttribute("href"))).toEqual(linked ? [BILL] : []);
    expect(world.payments).toEqual([]);
  });

  it("has no part for a bill split into installments, and shows the way to it", async () => {
    const world = setup({ open: 150_000, installments: 2 });
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("150000");
    await register();

    const dialog = await question();
    expect(dialog).toHaveTextContent(
      "Dê baixa só do valor pago na conta do salário. O resto continua em aberto.",
    );
    expect(within(dialog).queryByRole("button", { name: "É uma parte" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "É outro pagamento" })).toBeInTheDocument();
    expect(within(dialog).getByRole("link")).toHaveAttribute("href", BILL);
    expect(world.settlements).toEqual([]);
    expect(world.payments).toEqual([]);
  });

  it("asks with what is left now, not with what was read a moment ago", async () => {
    const world = setup();
    const { queryClient } = renderPage(<EmployeePaymentFormPage />);
    queryClient.setQueryDefaults(employeePaymentKeys.all, { staleTime: DEFAULT_STALE_TIME });
    await fillPaid("100000");
    world.open = 250_000;
    await register();

    expect(await question()).toHaveAccessibleName(asksAbout("R$ 2.500,00"));
  });

  it("gives the part of a closed month, and refuses the whole salary there", async () => {
    const world = setup();
    const message = "O mês 12/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.";
    server.use(
      http.post("/employee-payments", ({ response }) =>
        response(422).json({
          error: { code: "period_closed", message, field: "reference_month", scope: "month", month: "2026-12" },
        }),
      ),
    );
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("100000");
    await register();
    await answer("É o salário inteiro");
    await waitFor(() => expect(formAlert()).toHaveTextContent(message));
    expect(screen.queryByRole("button", { name: /^Lançar em/ })).not.toBeInTheDocument();

    await register();
    await answer("É uma parte");
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(BILL));
    expect(world.settlements).toHaveLength(1);
  });

  it.each([
    ["see the pay", "settlement:create", /se houver um salário lançado automaticamente de 12\/2026 sem baixa, ele será cancelado\./],
    ["give a baixa", "employee_payment:read", /O salário lançado automaticamente de 12\/2026 será cancelado\./],
  ])("shows no amount and no part to who can't %s", async (_, permission, consequence) => {
    const world = setup();
    renderPage(<EmployeePaymentFormPage />, { membership: restrictedTo(...CLERK, permission) });
    await fillPaid("100000");
    expect(await screen.findByText(consequence, { ignore: "[role=status]" })).toBeInTheDocument();
    await register();

    const dialog = await question();
    expect(dialog).toHaveAccessibleName("Este pagamento é uma parte do salário de 12/2026?");
    expect(dialog).toHaveAccessibleDescription(
      "O salário deste mês pode já estar em Contas a pagar. Se for só uma parte do salário, peça a quem dá baixa em Contas a pagar.",
    );
    expect(dialog).not.toHaveTextContent("R$");
    expect(within(dialog).getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Voltar",
      "É o salário inteiro",
    ]);
    await answer("É o salário inteiro");
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(world.payments).toHaveLength(2);
    expect(world.settlements).toEqual([]);
  });

  it.each([
    ["Voltar", "{Enter}"],
    ["Escape", "{Escape}"],
  ])("sends nothing and keeps what was typed on %s", async (_, key) => {
    const world = setup();
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("100000");
    await userEvent.type(remark(), "Pago em dinheiro");
    await register();
    expect(await choice("É uma parte")).toHaveAccessibleDescription(
      hard("Faltarão R$ 2.000,00. A observação que você escreveu não fica guardada na baixa."),
    );
    await waitFor(async () => expect(await choice("Voltar")).toHaveFocus());
    await userEvent.keyboard(key);

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(submit()).toHaveFocus());
    expect(remark()).toHaveValue("Pago em dinheiro");
    expect(world.settlements).toEqual([]);
    expect(world.payments).toEqual([]);
  });

  it("sends the same baixa again, without asking, when the answer was lost", async () => {
    const world = setup();
    const info = vi.spyOn(notify, "info");
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("100000");
    await register();
    world.loses = true;
    await answer("É uma parte");
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    world.loses = false;
    await register();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(BILL));
    expect(world.settlements).toHaveLength(2);
    expect(world.settlements[1]).toEqual(world.settlements[0]);
    expect(info.mock.calls).toEqual([[ALREADY_SAVED]]);
  });

  it("asks again after a change, and “Registrar outro” gives another baixa", async () => {
    const world = setup();
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("100000");
    await register();
    world.loses = true;
    await answer("É uma parte");
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    world.loses = false;

    const paidOn = screen.getByRole("textbox", { name: "Data do pagamento" });
    await userEvent.clear(paidOn);
    await userEvent.type(paidOn, "04/01/2027");
    await register();
    expect(await question()).toHaveAccessibleName(asksAbout("R$ 2.000,00"));
    await answer("É uma parte");
    await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));
    expect(screen.getByRole("link", { name: "Abrir a conta do salário (abre em outra aba)" })).toHaveAttribute("href", BILL);

    await userEvent.click(screen.getByRole("button", { name: "Registrar outro" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(BILL));
    expect(world.settlements).toHaveLength(3);
    expect(world.settlements[2].key).not.toBe(world.settlements[1].key);
    expect(world.settlements[2].body).toEqual(world.settlements[1].body);
    expect(world.payments).toEqual([]);
  });

  it.each([
    ["settlement_exceeds_installment", 422, "O valor passa do que falta pagar desta parcela."],
    ["conflict", 409, "A conta mudou."],
  ])("says in the form that the bill changed (%s) and asks again with what is left now", async (code, status, message) => {
    const world = setup();
    const toast = vi.spyOn(notify, "error");
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("100000");
    await register();
    await question();
    world.refusal = () => Response.json(errorBody(code, message), { status });
    world.open = 150_000;
    await answer("É uma parte");
    await waitFor(() => expect(formAlert()).toHaveTextContent(message));
    await waitFor(() => expect(formAlert()).toHaveFocus());
    expect(toast).not.toHaveBeenCalled();

    await register();
    expect(await question()).toHaveAccessibleName(asksAbout("R$ 1.500,00"));
  });

  it.each([
    ["invalid", "A data não pode ser depois de hoje.", { field: "settled_on" }],
    [
      "period_closed",
      "A conta Sicredi Principal está fechada em 01/2027. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta.",
      { scope: "account", month: "2027-01" },
    ],
  ])("says a refusal of the date under Data do pagamento (%s)", async (code, message, details) => {
    const world = setup();
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("100000");
    await register();
    world.refusal = () => Response.json({ error: { code, message, ...details } }, { status: 422 });
    await answer("É uma parte");

    const field = screen.getByRole("textbox", { name: "Data do pagamento" });
    await waitFor(() => expect(field).toHaveAccessibleDescription(expect.stringContaining(message)));
    await waitFor(() => expect(field).toHaveFocus());
  });

  it("asks nothing about a value equal to a salary with no baixa", async () => {
    const world = setup();
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("300000");
    await register();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(world.payments).toHaveLength(1);
    expect(world.settlements).toEqual([]);
  });

  it("leaves it to the server when the salary can't be read", async () => {
    const world = setup();
    server.use(
      http.get("/employee-payments", ({ response }) =>
        response.untyped(Response.json(errorBody("internal", "Erro interno."), { status: 500 })),
      ),
    );
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("100000");
    await register();

    expect(await screen.findByRole("alertdialog", { name: OLD_WINDOW })).toHaveTextContent(SMALLER);
    expect(world.payments).toHaveLength(1);
  });

  it.each<[string, string[] | null, number | null, string]>([
    ["who sees the pay", null, 50_000, "Digite o valor já sem ele."],
    ["who can't see it", CLERK, null, "Peça o valor já sem ele a quem vê os pagamentos."],
  ])("confirms the whole salary of a past month with a vale, for %s", async (_, can, advances_amount, text) => {
    const world = setup();
    serveEmployeePayments(() => []);
    serveMonthSalary({ has_advances: true, advances_amount });
    renderPage(<EmployeePaymentFormPage />, can ? { membership: restrictedTo(...can) } : undefined);
    await fillPaid("300000");
    await register();
    if (can) await answer("É o salário inteiro");
    const dialog = await screen.findByRole("alertdialog", { name: WHOLE_CONFIRM });
    expect(dialog).toHaveTextContent(text);
    expect(world.payments).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar o salário inteiro" }));
    await waitFor(() => expect(world.payments).toHaveLength(1));
  });

  it.each<[string, string[] | null, string, boolean]>([
    ["with the way to the bill first", null, "Para pagar o salário, abra a conta e dê baixa.", true],
    [
      "without it to who can't open the bill",
      [...CLERK, "employee_payment:read"],
      "Para pagar o salário, peça a quem dá baixa em Contas a pagar.",
      false,
    ],
  ])("says that the full salary pays again a vale already taken off the open bill, %s", async (_, can, text, linked) => {
    const world = setup({ amount: 250_000 });
    serveEmployeePayments((query) =>
      query.get("origin") === "scheduled_salary"
        ? [
            anEmployeePayment({
              origin: "scheduled_salary",
              reference_month: "2026-12",
              gross_amount: 300_000,
              amount: 250_000,
              open_amount: 250_000,
            }),
          ]
        : [],
    );
    serveMonthSalary({ has_advances: true, advances_amount: 50_000 });
    renderPage(<EmployeePaymentFormPage />, can ? { membership: restrictedTo(...can) } : undefined);
    await fillPaid("300000");
    await register();

    const dialog = await screen.findByRole("alertdialog", { name: WHOLE_CONFIRM });
    expect(dialog).toHaveTextContent(
      "O vale já foi descontado do salário lançado automaticamente, que tem R$ 2.500,00 em aberto. O valor digitado é maior: se for o salário cheio, o vale será pago outra vez.",
    );
    expect(dialog).toHaveTextContent("o salário lançado automaticamente será cancelado.");
    expect(dialog).toHaveTextContent(text);
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus());
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    const confirm = within(dialog).getByRole("button", { name: "Registrar assim mesmo" });
    const links = within(dialog).queryAllByRole("link", { name: "Abrir a conta do salário" });
    expect(links.map((link) => link.getAttribute("href"))).toEqual(linked ? [BILL] : []);
    for (const link of links) {
      expect(link.compareDocumentPosition(confirm) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    }
    expect(world.payments).toEqual([]);
    await userEvent.click(confirm);
    await waitFor(() => expect(world.payments).toHaveLength(1));
  });

  it.each<[string, Partial<MonthSalary> | null, string, string]>([
    ["the same amount", { has_advances: true, advances_amount: 50_000 }, "250000", "Há R$ 500,00 de vale de 12/2026 registrado."],
    ["the full salary, with the month unread", null, "300000", "Não foi possível conferir se há outro vale de 12/2026."],
  ])("leads to the open bill that already has the vale off it, for %s", async (_, month, amount, vale) => {
    const world = setup({ amount: 250_000 });
    serveEmployeePayments((query) =>
      query.get("origin") === "scheduled_salary"
        ? [
            anEmployeePayment({
              origin: "scheduled_salary",
              reference_month: "2026-12",
              gross_amount: 300_000,
              amount: 250_000,
              open_amount: 250_000,
            }),
          ]
        : [],
    );
    if (month) serveMonthSalary(month);
    else {
      server.use(
        http.get("/employee-payments/month-salary", ({ response }) =>
          response.untyped(Response.json(errorBody("internal", "Erro interno."), { status: 500 })),
        ),
      );
    }
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid(amount);
    await register();

    const dialog = await screen.findByRole("alertdialog", { name: WHOLE_CONFIRM });
    expect(dialog).toHaveTextContent(vale);
    expect(dialog).toHaveTextContent("que tem R$ 2.500,00 em aberto.");
    expect(dialog).toHaveTextContent("o salário lançado automaticamente será cancelado.");
    expect(dialog).not.toHaveTextContent("Digite o valor já sem ele");
    if (month) expect(dialog).toHaveTextContent("É o mesmo valor digitado.");
    else expect(dialog).toHaveTextContent("o vale será pago outra vez.");
    expect(within(dialog).getByRole("link", { name: "Abrir a conta do salário" })).toHaveAttribute("href", BILL);
    expect(world.payments).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar assim mesmo" }));
    await waitFor(() => expect(world.payments).toHaveLength(1));
  });

  it.each([
    ["the first read", 1],
    ["the read after the answer", 2],
  ])("saves nothing, and says so, when the person leaves during %s", async (_, held) => {
    const world = setup();
    const error = vi.spyOn(notify, "error");
    let release = () => {};
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    let reads = 0;
    server.use(
      http.get("/employee-payments/month-salary", async ({ response }) => {
        reads += 1;
        if (reads === held) await gate;
        return response(200).json({ data: NO_VALE });
      }),
    );
    const { unmount } = renderPage(<EmployeePaymentFormPage />);
    await fillPaid("100000");
    await register();
    if (held === 2) await answer("É o salário inteiro");
    await waitFor(() => expect(reads).toBe(held));
    unmount();
    release();
    await waitFor(() => expect(error).toHaveBeenCalledWith(LEFT));
    expect(world.payments).toEqual([]);
  });

  it("doesn't hold the save for a connection", async () => {
    server.use(http.get("/employee-payments", () => HttpResponse.error()));
    const client = createQueryClient({ onUnauthenticated: vi.fn() });
    onlineManager.setOnline(false);
    await expect(client.fetchQuery(scheduledSalaryQueryOptions(EMPLOYEE_ID, "2026-12"))).rejects.toMatchObject({ status: 0 });
  });

  it("says in step 1 that the choice comes later, and no longer that the salary will be canceled", async () => {
    setup();
    renderPage(<EmployeePaymentFormPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Funcionário" }));
    await userEvent.click(await screen.findByRole("option", { name: /^José da Silva/ }));
    expect(await screen.findByText(/Ao registrar este pagamento, ele será cancelado\.$/)).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "100000");
    expect(
      await screen.findByText(
        "Já existe um salário lançado automaticamente para 12/2026. Se este pagamento for uma parte dele, você escolhe ao registrar.",
      ),
    ).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await screen.findByRole("radio", { name: "A pagar" });
    expect(screen.queryByText(/será cancelado/)).not.toBeInTheDocument();
  });

  it("clears the form for the next payment, which is asked about what is left", async () => {
    const world = setup();
    renderPage(<EmployeePaymentFormPage />);
    await fillPaid("100000");
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outro" })[0]!);
    await answer("É uma parte");
    expect(
      await screen.findByText(/^Baixa feita\. Faltam R\$ 2\.000,00 do salário de 12\/2026\. Formulário limpo\./),
    ).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();

    await fillPaid("200000");
    await register();
    expect(await question()).toHaveAccessibleName(asksAbout("R$ 2.000,00"));
    expect(world.settlements).toHaveLength(1);
  });
});
