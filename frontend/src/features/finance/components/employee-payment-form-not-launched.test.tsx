import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { LOST, formAlert } from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import type { MonthSalary } from "../api/employee-payments";
import {
  EMPLOYEE_ID,
  EMPLOYEE_PAYMENT_ID,
  anEmployeePayment,
  serveEmployeePayments,
  serveEmploymentKind,
} from "../test/employee-payments";
import { aCategory, anAccount } from "../test/factories";
import { renderPage, serveAccounts, serveCategories, servePartners } from "../test/helpers";
import { EmployeePaymentFormPage } from "./employee-payment-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const PAYMENT = `/financeiro/pagamentos-a-funcionarios/${EMPLOYEE_PAYMENT_ID}`;
const QUESTION = "O salário de 01/2027 ainda não foi lançado. Este pagamento é uma parte dele?";
const NOT_LAUNCHED = "O salário automático de 01/2027 não será lançado.";
const WHOLE = "É o salário inteiro";

const hard = (text: string) => text.replaceAll("R$ ", "R$\u00a0");

const WHOLE_CONFIRM = "Registrar o salário inteiro de 01/2027?";
const CONFIRM = "Registrar o salário inteiro";
const UNCHECKED = "Não foi possível conferir se há vale de 01/2027. Registrar assim mesmo?";
const STAYS = "O vale não sai de um salário lançado à mão. Digite o valor já sem ele.";
const STAYS_FOR_CLERK =
  "O vale não sai de um salário lançado à mão. Peça o valor já sem ele a quem vê os pagamentos.";
const CLERK = ["employee_payment:create", "partner:read", "category:read", "account:read"] as const;

const TO_LAUNCH: MonthSalary = {
  will_launch: true,
  left_amount: 300_000,
  advances_amount: 0,
  has_advances: false,
};

function setup(month: Partial<MonthSalary> | null = {}) {
  sessionStorage.clear();
  servePartners([aPartner({ id: EMPLOYEE_ID, name: "José da Silva", types: ["employee"] })]);
  serveCategories([aCategory({ name: "Salários" })]);
  serveAccounts([anAccount()]);
  serveEmploymentKind(() => "registered");
  serveEmployeePayments(() => []);
  const asked: Record<string, string>[] = [];
  const next: (Partial<MonthSalary> | null)[] = [];
  server.use(
    http.get("/employee-payments/month-salary", ({ request, response }) => {
      asked.push(Object.fromEntries(new URL(request.url).searchParams));
      const read = asked.length > 1 && next.length > 0 ? (next.shift() ?? null) : month;
      return read === null
        ? response.untyped(Response.json(errorBody("not_found", "Registro não encontrado."), { status: 404 }))
        : response(200).json({ data: { ...TO_LAUNCH, ...read } });
    }),
  );
  const world = {
    asked,
    next,
    answers: [] as (() => Response)[],
    keys: [] as (string | null)[],
    payments: [] as components["schemas"]["RegisterEmployeePaymentBody"][],
  };
  server.use(
    http.post("/employee-payments", async ({ request, response }) => {
      world.payments.push(await request.json());
      world.keys.push(request.headers.get("Idempotency-Key"));
      const answer = world.answers.shift();
      if (answer) return response.untyped(answer());
      return response(201).json({ data: anEmployeePayment(), salary_duplicate: null });
    }),
  );
  return world;
}

async function fill({ month = "01/2027", amount = "100000", paid = true } = {}) {
  await userEvent.click(await screen.findByRole("combobox", { name: "Funcionário" }));
  await userEvent.click(await screen.findByRole("option", { name: /^José da Silva/ }));
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Salário"));
  const field = screen.getByRole("textbox", { name: /^Mês de referência/ });
  await userEvent.clear(field);
  await userEvent.type(field, month);
  await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), amount);
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Salários"));
  if (!paid) return;
  await userEvent.click(screen.getByRole("radio", { name: "Já foi pago" }));
  await waitFor(() =>
    expect(screen.getByRole("combobox", { name: "Pago com a conta" })).toHaveTextContent("Sicredi Principal"),
  );
}

const register = () => userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
const question = () => screen.findByRole("alertdialog", { name: QUESTION });
const choice = async (name: string) => within(await question()).getByRole("button", { name });
const answer = async (name: string) => userEvent.click(await choice(name));

describe("a Salário of a month not launched yet (#183, AC-19 and AC-20)", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-20T15:00:00Z") });
  });
  afterEach(() => void vi.useRealTimers());

  it("asks before sending anything and says what each answer does", async () => {
    const world = setup();
    renderPage(<EmployeePaymentFormPage />);
    await fill();
    await register();
    expect(await choice("É uma parte")).toHaveAccessibleDescription(
      "Fica registrado como Adiantamento (vale) de 01/2027 e sai do salário automático, se ele for lançado.",
    );
    expect(await choice(WHOLE)).toHaveAccessibleDescription(NOT_LAUNCHED);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    expect(world.payments).toEqual([]);

    await answer("Voltar");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(world.payments).toEqual([]);
    expect(router.push).not.toHaveBeenCalled();
  });

  it.each([
    ["paid", true, "paid_from"],
    ["to pay", false, "due_on"],
  ])("registers the part as a vale of that month, %s, with what was typed", async (_, paid, field) => {
    const world = setup();
    renderPage(<EmployeePaymentFormPage />);
    await fill({ paid });
    await userEvent.type(screen.getByRole("textbox", { name: /^Observações/ }), "Combinado");
    await register();
    await answer("É uma parte");
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(world.payments).toHaveLength(1);
    expect(world.payments[0]).toMatchObject({
      employee_id: EMPLOYEE_ID,
      kind: "advance",
      reference_month: "2027-01",
      amount: 100_000,
      notes: "Combinado",
    });
    expect(world.payments[0]).toHaveProperty(field);
  });

  it("registers the whole salary as today", async () => {
    const world = setup();
    renderPage(<EmployeePaymentFormPage />);
    await fill();
    await register();
    await answer(WHOLE);
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(world.payments).toHaveLength(1);
    expect(world.payments[0]).toMatchObject({ kind: "salary", reference_month: "2027-01", amount: 100_000 });
    expect(world.payments[0]).not.toHaveProperty("confirm_smaller_salary");
  });

  it("asks again when the month was launched while the question was open", async () => {
    const world = setup();
    world.answers.push(() =>
      Response.json(errorBody("salary_smaller_than_automatic", "O automático será cancelado."), { status: 422 }),
    );
    renderPage(<EmployeePaymentFormPage />);
    await fill();
    await register();
    await answer(WHOLE);
    expect(await screen.findByRole("alertdialog", { name: "Cancelar o salário automático?" })).toBeInTheDocument();
    expect(world.payments).toHaveLength(1);
  });

  it("sends the same vale again, without asking twice, when the answer was lost", async () => {
    const world = setup();
    world.answers.push(() => HttpResponse.error());
    renderPage(<EmployeePaymentFormPage />);
    await fill();
    await register();
    await answer("É uma parte");
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    await register();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(world.payments).toHaveLength(2);
    expect(world.payments[1]).toEqual(world.payments[0]);
    expect(world.payments[1].kind).toBe("advance");
    expect(world.keys[1]).toBe(world.keys[0]);
  });

  it("asks the server about that month, and says what is left", async () => {
    const world = setup({ left_amount: 250_000 });
    renderPage(<EmployeePaymentFormPage />);
    await fill();
    await register();
    expect(await question()).toHaveTextContent("Faltam R$ 2.500,00 a pagar, já sem os vales e os descontos.");
    expect(world.asked).toEqual([{ employee_id: EMPLOYEE_ID, reference_month: "2027-01" }]);
  });

  it("asks once more before the whole salary of a month with a vale (AC-20)", async () => {
    const world = setup({ left_amount: 250_000, advances_amount: 50_000, has_advances: true });
    renderPage(<EmployeePaymentFormPage />);
    await fill();
    await register();
    expect(await choice(WHOLE)).toHaveAccessibleDescription(
      `${NOT_LAUNCHED} ${STAYS}`,
    );
    await answer(WHOLE);
    const dialog = await screen.findByRole("alertdialog", { name: WHOLE_CONFIRM });
    expect(screen.getAllByRole("alertdialog")).toHaveLength(1);
    expect(dialog).toHaveAccessibleDescription(
      expect.stringContaining(hard("Há R$ 500,00 de vale de 01/2027 registrado.")),
    );
    expect(dialog).toHaveAccessibleDescription(expect.stringContaining(STAYS));
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus());
    expect(world.payments).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: CONFIRM }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(world.payments.map(({ kind }) => kind)).toEqual(["salary"]);
  });

  it.each([
    ["equal to what is left", "200000"],
    ["above it, as the whole salary after a part", "300000"],
  ])("has no part for a value %s, and saves only with the yes", async (_, amount) => {
    const world = setup({ left_amount: 200_000, advances_amount: 100_000, has_advances: true });
    renderPage(<EmployeePaymentFormPage />);
    await fill({ amount });
    await register();
    const dialog = await screen.findByRole("alertdialog", { name: WHOLE_CONFIRM });
    expect(dialog).toHaveTextContent("Há R$ 1.000,00 de vale de 01/2027 registrado.");
    expect(dialog).toHaveTextContent(STAYS);
    expect(dialog).toHaveTextContent("Faltam R$ 2.000,00 a pagar, já sem os vales e os descontos.");
    expect(within(dialog).queryByRole("button", { name: "É uma parte" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(world.payments).toEqual([]);

    await register();
    await userEvent.click(await screen.findByRole("button", { name: CONFIRM }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(world.payments.map(({ kind }) => kind)).toEqual(["salary"]);
  });

  it.each([
    ["a small value", "100"],
    ["a value above any salary", "99999900"],
  ])("asks who can't see the pay the same, without what is left, for %s", async (_, amount) => {
    const world = setup({ left_amount: null, advances_amount: null, has_advances: true });
    renderPage(<EmployeePaymentFormPage />, { membership: restrictedTo(...CLERK) });
    await fill({ amount });
    await register();
    const dialog = await question();
    expect(dialog).toHaveTextContent("Há vale de 01/2027 registrado.");
    expect(dialog).not.toHaveTextContent("R$");
    expect(dialog).not.toHaveTextContent("paga ou passa do que falta");
    expect(await choice("É uma parte")).toHaveAccessibleDescription(
      "Fica registrado como Adiantamento (vale) de 01/2027. O salário automático, se for lançado, desconta só o que couber nele.",
    );
    await answer(WHOLE);
    const confirm = await screen.findByRole("alertdialog", { name: WHOLE_CONFIRM });
    expect(confirm).toHaveTextContent("Há vale de 01/2027 registrado.");
    expect(confirm).toHaveTextContent(STAYS_FOR_CLERK);
    expect(confirm).not.toHaveTextContent("Digite o valor");
    expect(confirm).not.toHaveTextContent("R$");
    expect(confirm).not.toHaveTextContent("paga ou passa do que falta");
    expect(world.payments).toEqual([]);
  });

  it.each<[string, Parameters<typeof fill>[0], Parameters<typeof setup>[0], number]>([
    ["for the current month", { month: "12/2026" }, {}, 1],
    ["for the current month, for a value that covers what is left", { month: "12/2026", amount: "300000" }, {}, 1],
    ["for a month already past", { month: "11/2026" }, {}, 1],
    ["for a month that won't be launched", {}, { will_launch: false }, 1],
  ])("asks nothing %s", async (_, typed, month, reads) => {
    const world = setup(month);
    renderPage(<EmployeePaymentFormPage />);
    await fill(typed);
    await register();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(world.asked).toHaveLength(reads);
    expect(world.payments.map(({ kind }) => kind)).toEqual(["salary"]);
  });

  it("doesn't ask who can't see the pay if it is a part of a salary that won't be launched", async () => {
    const world = setup({ will_launch: false, left_amount: null, advances_amount: null });
    renderPage(<EmployeePaymentFormPage />, { membership: restrictedTo(...CLERK) });
    await fill();
    await register();
    await waitFor(() => expect(world.payments.map(({ kind }) => kind)).toEqual(["salary"]));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it.each<[string, Partial<MonthSalary>, string[] | null, string]>([
    ["who sees the pay", { advances_amount: 50_000 }, null, STAYS],
    ["who can't see it", { advances_amount: null }, [...CLERK], STAYS_FOR_CLERK],
  ])("confirms the whole salary of a month with a vale that won't be launched, for %s", async (_, month, can, stays) => {
    const world = setup({ will_launch: false, left_amount: null, has_advances: true, ...month });
    renderPage(<EmployeePaymentFormPage />, can ? { membership: restrictedTo(...can) } : undefined);
    await fill();
    await register();
    const dialog = await screen.findByRole("alertdialog", { name: WHOLE_CONFIRM });
    expect(dialog).toHaveTextContent(stays);
    expect(dialog).not.toHaveTextContent(NOT_LAUNCHED);
    expect(world.payments).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: CONFIRM }));
    await waitFor(() => expect(world.payments.map(({ kind }) => kind)).toEqual(["salary"]));
  });

  it("says that the vale could not be checked, and still lets it be registered", async () => {
    const world = setup(null);
    renderPage(<EmployeePaymentFormPage />);
    await fill();
    await register();
    const dialog = await screen.findByRole("alertdialog", { name: UNCHECKED });
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(world.payments).toEqual([]);

    await register();
    await userEvent.click(
      within(await screen.findByRole("alertdialog", { name: UNCHECKED })).getByRole("button", { name: "Registrar" }),
    );
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(world.payments.map(({ kind }) => kind)).toEqual(["salary"]);
  });

  it("asks again when a vale was registered by someone else before the save", async () => {
    const world = setup();
    const more = { has_advances: true, left_amount: 220_000, advances_amount: 80_000 };
    world.next.push({ has_advances: true, left_amount: 250_000, advances_amount: 50_000 }, more, more);
    renderPage(<EmployeePaymentFormPage />);
    await fill();
    await register();
    await answer(WHOLE);
    const first = await screen.findByRole("alertdialog", { name: WHOLE_CONFIRM });
    expect(first).toHaveTextContent("Há R$ 500,00 de vale de 01/2027 registrado.");
    await userEvent.click(within(first).getByRole("button", { name: CONFIRM }));
    expect(await screen.findByText("O vale de 01/2027 mudou desde a sua resposta.")).toBeInTheDocument();
    const second = screen.getByRole("alertdialog", { name: WHOLE_CONFIRM });
    expect(second).toHaveTextContent("Há R$ 800,00 de vale de 01/2027 registrado.");
    expect(world.payments).toEqual([]);
    await userEvent.click(within(second).getByRole("button", { name: CONFIRM }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(world.payments).toHaveLength(1);
    expect(world.asked).toHaveLength(4);
  });

  it("sends the month the person saw, and after a change keeps what was typed, reads again and asks", async () => {
    const message =
      "Os vales ou o salário deste mês mudaram depois que você abriu esta tela. Confira o mês de novo antes de salvar.";
    const world = setup({ will_launch: false, month_seen: "first" });
    world.answers.push(() => Response.json(errorBody("salary_month_changed", message), { status: 409 }));
    world.next.push({ will_launch: false, has_advances: true, advances_amount: 50_000, month_seen: "second" });
    renderPage(<EmployeePaymentFormPage />);
    await fill();
    await userEvent.type(screen.getByRole("textbox", { name: /^Observações/ }), "Combinado");
    await register();
    await waitFor(() => expect(formAlert()).toHaveTextContent(message));
    expect(screen.getByRole("textbox", { name: /^Observações/ })).toHaveValue("Combinado");
    expect(world.payments.map(({ month_seen }) => month_seen)).toEqual(["first"]);

    world.next.push({ will_launch: false, has_advances: true, advances_amount: 50_000, month_seen: "third" });
    await register();
    const dialog = await screen.findByRole("alertdialog", { name: WHOLE_CONFIRM });
    expect(dialog).toHaveTextContent("Há R$ 500,00 de vale de 01/2027 registrado.");
    await userEvent.click(within(dialog).getByRole("button", { name: CONFIRM }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(world.payments.map(({ month_seen }) => month_seen)).toEqual(["first", "second"]);
  });

  it("sends the same month again when the answer was lost", async () => {
    const world = setup({ will_launch: false, month_seen: "first" });
    world.answers.push(() => HttpResponse.error());
    renderPage(<EmployeePaymentFormPage />);
    await fill();
    await register();
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    await register();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(world.payments).toHaveLength(2);
    expect(world.payments[1]).toEqual(world.payments[0]);
    expect(world.asked).toHaveLength(1);
  });

  it.each<[string, Partial<MonthSalary>, string | null]>([
    ["a vale", { month_seen: "first" }, "É uma parte"],
    ["an API that doesn't answer it", { will_launch: false }, null],
  ])("sends no month for %s", async (_, month, choose) => {
    const world = setup(month);
    renderPage(<EmployeePaymentFormPage />);
    await fill();
    await register();
    if (choose) await answer(choose);
    await waitFor(() => expect(world.payments).toHaveLength(1));
    expect(world.payments[0]).not.toHaveProperty("month_seen");
  });
});
