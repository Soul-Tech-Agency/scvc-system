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

import type { EmployeePayment } from "../api/employee-payments";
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

type EmployeeData = components["schemas"]["EmployeeData"];

const hard = (text: string) => text.replaceAll("R$ ", "R$\u00a0");

function setup({
  registered = [],
  advances = [],
  waiting = 0,
  employee = {},
}: {
  registered?: EmployeePayment[];
  advances?: EmployeePayment[];
  waiting?: number;
  employee?: Partial<EmployeeData>;
} = {}) {
  sessionStorage.clear();
  servePartners([aPartner({ id: EMPLOYEE_ID, name: "José da Silva", types: ["employee"] })]);
  serveCategories([aCategory({ name: "Salários" })]);
  serveAccounts([anAccount()]);
  serveEmploymentKind(() => "registered", { salary: 300_000, salary_starts_month: "2026-11", ...employee });
  const lists = serveEmployeePayments(
    (query) => {
      if (query.get("kind") === "advance") return advances;
      const origin = query.get("origin");
      return registered.filter(
        (each) => each.reference_month === query.get("from_month") && (origin === null || each.origin === origin),
      );
    },
    undefined,
    (query) => (query.get("kind") === "advance" ? waiting : 0),
  );
  const world = {
    lists,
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
      "Fica registrado como Adiantamento (vale) de 01/2027 e sai do salário quando ele for lançado.",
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

  const vale = { kind: "advance", reference_month: "2027-01", amount: 50_000 };

  it.each([
    ["of the month", { advances: [anEmployeePayment(vale)] }],
    [
      "that goes on to other months",
      {
        advances: [
          anEmployeePayment({
            ...vale,
            advance_carry: { deductions: [], waiting_amount: 50_000, stopped_by_month: null },
          }),
        ],
        waiting: 50_000,
      },
    ],
    [
      "but not the one of another month, nor the one already taken off",
      {
        advances: [
          anEmployeePayment(vale),
          anEmployeePayment({ ...vale, id: "p2", reference_month: "2026-12" }),
          anEmployeePayment({ ...vale, id: "p3", deducted_amount: 50_000 }),
        ],
      },
    ],
  ])("says in the whole salary how much vale it doesn't take: the one %s (AC-20)", async (_, given) => {
    setup(given);
    renderPage(<EmployeePaymentFormPage />);
    await fill();
    await register();
    await waitFor(async () =>
      expect(await choice(WHOLE)).toHaveAccessibleDescription(
        hard(
          `${NOT_LAUNCHED} Há R$ 500,00 de vale a descontar, que não sai de um salário lançado à mão. Digite o valor já sem ele.`,
        ),
      ),
    );
  });

  it.each<[string, Parameters<typeof fill>[0], Parameters<typeof setup>[0]]>([
    ["for the current month", { month: "12/2026" }, {}],
    ["for a month already past", { month: "11/2026" }, {}],
    ["for the whole pay", { amount: "300000" }, {}],
    ["when a Salário of that month was typed by hand", {}, { registered: [anEmployeePayment({ reference_month: "2027-01" })] }],
    ["for who has no automatic salary", {}, { employee: { salary: null } }],
    ["for who left", {}, { employee: { status: "terminated" } }],
    ["for a month before the first automatic salary", {}, { employee: { salary_starts_month: "2027-02" } }],
  ])("asks nothing %s", async (_, typed, given) => {
    const world = setup(given);
    renderPage(<EmployeePaymentFormPage />);
    await fill(typed);
    await register();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PAYMENT));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(world.payments.map(({ kind }) => kind)).toEqual(["salary"]);
  });

  it("asks who can't open the employees' records too", async () => {
    setup();
    renderPage(<EmployeePaymentFormPage />, {
      membership: restrictedTo(
        "employee_payment:create",
        "employee_payment:read",
        "partner:read",
        "category:read",
        "account:read",
      ),
    });
    await fill();
    await register();
    expect(await question()).toBeInTheDocument();
  });
});
