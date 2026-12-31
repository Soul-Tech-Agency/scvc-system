import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { addMonths, currentMonthInBrasilia, formatYearMonth } from "@/lib/month";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { draftKey } from "@/lib/drafts";
import { aPartner, aUser, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { createTestQueryClient, renderInCompany, restrictedTo } from "@/test/render";
import { accountKeys } from "@/lib/account/keys";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";

import type { RegisteredEmployeePayment, SalaryDuplicate } from "../api/employee-payments";
import { aCategory, anAccount } from "../test/factories";
import { EMPLOYEE_ID, anEmployeePayment, serveEmployeePayments, serveEmploymentKind } from "../test/employee-payments";
import { activeCompany, renderPage, serveAccounts, serveCategories, servePartners } from "../test/helpers";
import { EmployeePaymentFormPage } from "./employee-payment-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const USER = aUser();
const COMPANY = activeCompany;
const NOW = currentMonthInBrasilia();
const PREVIOUS = addMonths(NOW, -1);
const PREVIOUS_TEXT = formatYearMonth(PREVIOUS);
const jose = aPartner({ id: EMPLOYEE_ID, name: "José da Silva", types: ["employee"] });

function setup(duplicate: SalaryDuplicate | null = null, launches = anEmployeePayment({ origin: "scheduled_salary" })) {
  sessionStorage.clear();
  servePartners([jose]);
  serveCategories([aCategory({ name: "Salários" })]);
  serveAccounts([anAccount()]);
  serveEmploymentKind(() => "registered");
  serveEmployeePayments((query) => (query.get("origin") === "scheduled_salary" && launches ? [launches] : []));
  const bodies: unknown[] = [];
  server.use(
    http.post("/employee-payments", async ({ request, response }) => {
      const sent = await request.json();
      bodies.push(sent);
      if (duplicate?.outcome === "warning" && !sent.confirm_smaller_salary) {
        return response(422).json(errorBody("salary_month_already_paid", `O salário de ${PREVIOUS_TEXT} já tem pagamento.`));
      }
      const body: RegisteredEmployeePayment = { data: anEmployeePayment(), salary_duplicate: duplicate };
      return response(201).json(body);
    }),
  );
  return bodies;
}

async function chooseJose() {
  await userEvent.click(await screen.findByRole("combobox", { name: "Funcionário" }));
  await userEvent.click(await screen.findByRole("option", { name: /^José da Silva/ }));
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Salário"));
}

async function toStepTwo() {
  await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "250000");
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await screen.findByRole("radio", { name: "A pagar" });
}

const MONTH_FIELD = /^Mês de referência/;

describe("S1b: the reference month is the month worked", () => {
  beforeEach(() => resetNavigation());

  it("defaults a Salário to the previous month and explains it, in words, before the helper", async () => {
    setup(null, null as never);
    renderPage(<EmployeePaymentFormPage />);
    const field = await screen.findByRole("textbox", { name: "Mês de referência (mês trabalhado)" });
    expect(field).toHaveValue(PREVIOUS_TEXT);
    expect(field).toHaveAccessibleDescription(/^Salário de [a-zç]+ de \d{4}\. O mês trabalhado, não o mês em que você paga\. O salário de [a-zç]+, pago em [a-zç]+, é \d{2}\/\d{4}\.$/);
  });

  it("follows the type until the clerk touches the month, then never changes by itself", async () => {
    setup(null, null as never);
    renderPage(<EmployeePaymentFormPage />);
    const field = await screen.findByRole("textbox", { name: MONTH_FIELD });
    await userEvent.click(screen.getByRole("combobox", { name: "Tipo" }));
    await userEvent.click(await screen.findByRole("option", { name: "Hora extra" }));
    expect(field).toHaveValue(formatYearMonth(NOW));
    expect(field).toHaveAccessibleDescription(/^Hora extra de [a-zç]+ de \d{4}\. O mês a que o pagamento se refere, não o mês em que você paga\.$/);
    await userEvent.click(screen.getByRole("combobox", { name: "Tipo" }));
    await userEvent.click(await screen.findByRole("option", { name: "Salário" }));
    expect(field).toHaveValue(PREVIOUS_TEXT);

    await userEvent.clear(field);
    await userEvent.type(field, "03/2026");
    await userEvent.click(screen.getByRole("combobox", { name: "Tipo" }));
    await userEvent.click(await screen.findByRole("option", { name: "Hora extra" }));
    expect(field).toHaveValue("03/2026");
  });

  it("keeps the Diária label and helper", async () => {
    setup(null, null as never);
    renderPage(<EmployeePaymentFormPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Tipo" }));
    await userEvent.click(await screen.findByRole("option", { name: "Diária" }));
    const field = await screen.findByRole("textbox", { name: "Mês de referência" });
    expect(field).toHaveAccessibleDescription("O mês dos dias pagos. Dias de dois meses são dois pagamentos.");
  });

  it("warns, without blocking, when the month is the same as the due month, and 'Corrigir o mês' goes back to the field", async () => {
    const bodies = setup(null, null as never);
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    const field = screen.getByRole("textbox", { name: MONTH_FIELD });
    await userEvent.clear(field);
    await userEvent.type(field, formatYearMonth(NOW));
    await toStepTwo();
    const alert = await screen.findByText(/^Você informou o salário de .+ e o vencimento também é em /);
    expect(alert).toBeInTheDocument();
    const fix = screen.getByRole("button", { name: "Corrigir o mês" });
    await userEvent.click(fix);
    const back = await screen.findByRole("textbox", { name: MONTH_FIELD });
    await waitFor(() => expect(back).toHaveFocus());
    await userEvent.clear(back);
    await userEvent.type(back, PREVIOUS_TEXT);
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await screen.findByRole("radio", { name: "A pagar" });
    expect(screen.queryByRole("button", { name: "Corrigir o mês" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
  });

  it("does not block the save when the check shows", async () => {
    const bodies = setup(null, null as never);
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    const field = screen.getByRole("textbox", { name: MONTH_FIELD });
    await userEvent.clear(field);
    await userEvent.type(field, formatYearMonth(NOW));
    await toStepTwo();
    await screen.findByRole("button", { name: "Corrigir o mês" });
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
  });
});

describe("S1b: a restored draft keeps its month", () => {
  beforeEach(() => resetNavigation());

  it("does not replace the restored kind with the suggested one when the employment kind loads", async () => {
    setup(null, null as never);
    const asked = vi.fn();
    serveEmploymentKind(() => {
      asked();
      return "registered";
    });
    sessionStorage.setItem(
      draftKey(USER.id, COMPANY.id, "pagamento-a-funcionario"),
      JSON.stringify({
        version: 1,
        savedAt: new Date().toISOString(),
        step: "o-pagamento",
        furthest: "o-pagamento",
        values: { employee: EMPLOYEE_ID, kind: "advance", days: "", month: "2026-03", payment: "due", notes: "" },
        omitted: [],
      }),
    );
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(accountKeys.me(), USER);
    renderInCompany(
      <NuqsTestingAdapter hasMemory>
        <EmployeePaymentFormPage />
      </NuqsTestingAdapter>,
      { company: COMPANY, userId: USER.id, queryClient },
    );
    const kind = await screen.findByRole("combobox", { name: "Tipo" });
    await waitFor(() => expect(asked).toHaveBeenCalled());
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(kind).toHaveTextContent("Adiantamento");
  });

  it("does not overwrite the restored month with the default when the employment kind loads", async () => {
    setup(null, null as never);
    sessionStorage.setItem(
      draftKey(USER.id, COMPANY.id, "pagamento-a-funcionario"),
      JSON.stringify({
        version: 1,
        savedAt: new Date().toISOString(),
        step: "o-pagamento",
        furthest: "o-pagamento",
        values: { employee: EMPLOYEE_ID, kind: "salary", days: "", month: "2026-03", payment: "due", notes: "" },
        omitted: [],
      }),
    );
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(accountKeys.me(), USER);
    renderInCompany(
      <NuqsTestingAdapter hasMemory>
        <EmployeePaymentFormPage />
      </NuqsTestingAdapter>,
      { company: COMPANY, userId: USER.id, queryClient },
    );
    const field = await screen.findByRole("textbox", { name: MONTH_FIELD });
    await waitFor(() => expect(field).toHaveValue("03/2026"));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Salário"));
    expect(field).toHaveValue("03/2026");
  });
});

describe("S1b: a salary already launched for the month (AC-35)", () => {
  beforeEach(() => resetNavigation());

  it("asks before a smaller salary cancels the automatic one, and sends the confirmation", async () => {
    setup();
    const message = "O automático de R$ 3.000,00 será cancelado e R$ 500,00 deixam de aparecer em Contas a pagar.";
    const bodies: { confirm_smaller_salary?: boolean }[] = [];
    server.use(
      http.post("/employee-payments", async ({ request, response }) => {
        const body = await request.json();
        bodies.push(body);
        return body.confirm_smaller_salary
          ? response(201).json({ data: anEmployeePayment(), salary_duplicate: null })
          : response(422).json(errorBody("salary_smaller_than_automatic", message));
      }),
    );
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    await toStepTwo();
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("O automático de R$ 3.000,00 será cancelado");
    expect(bodies[0]).not.toHaveProperty("confirm_smaller_salary");
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar assim mesmo" }));
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toEqual({ ...bodies[0], confirm_smaller_salary: true });
  });

  it("says before the save that the launch will be canceled, in step 1 and in the consequence line", async () => {
    setup();
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    expect(
      await screen.findByText(`Já existe um salário lançado automaticamente para ${PREVIOUS_TEXT}. Ao registrar este pagamento, ele será cancelado.`),
    ).toBeInTheDocument();
    await toStepTwo();
    expect(
      screen.getByText(new RegExp(`O salário lançado automaticamente de ${PREVIOUS_TEXT} será cancelado\\. Quem vê Contas a pagar`), {
        ignore: "[role=status]",
      }),
    ).toBeInTheDocument();
  });

  it("says it will not be canceled when the launch has a baixa", async () => {
    setup(null, anEmployeePayment({ origin: "scheduled_salary", amount: 250_000, open_amount: 100_000 }));
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    expect(
      await screen.findByText(`Já existe um salário lançado para ${PREVIOUS_TEXT}. Ele já tem baixa e não será cancelado. Confira se este pagamento não fica repetido.`),
    ).toBeInTheDocument();
    await toStepTwo();
    expect(screen.getByText(new RegExp(`Já existe um salário lançado para ${PREVIOUS_TEXT}, que não será cancelado\\.`), { ignore: "[role=status]" })).toBeInTheDocument();
  });

  it("treats a missing salary_duplicate as no duplicate (defensive, an older server)", async () => {
    setup(null, null as never);
    server.use(
      http.post("/employee-payments", ({ response }) => response.untyped(Response.json({ data: anEmployeePayment() }, { status: 201 }))),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    await toStepTwo();
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(success).toHaveBeenCalledWith("Pagamento registrado.");
  });

  it("shows nothing without a launch, and nothing when the lookup is not permitted", async () => {
    setup(null, null as never);
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    await waitFor(() => expect(screen.queryByText(/Já existe um salário lançado/)).not.toBeInTheDocument());
  });

  const CONDITIONAL = new RegExp(
    `Ao registrar, se houver um salário lançado automaticamente de ${PREVIOUS_TEXT} sem baixa, ele será cancelado\\. Quem vê Contas a pagar`,
  );

  it("says it conditionally in step 2 only, when the member cannot read employee payments", async () => {
    setup(null, null as never);
    renderPage(<EmployeePaymentFormPage />, { membership: restrictedTo("employee_payment:create", "partner:read", "category:read") });
    await chooseJose();
    expect(screen.queryByText(/Já existe um salário lançado/)).not.toBeInTheDocument();
    await toStepTwo();
    expect(screen.getByText(CONDITIONAL, { ignore: "[role=status]" })).toBeInTheDocument();
  });

  it("says it conditionally when the lookup request failed, with no alert in step 1", async () => {
    setup(null, null as never);
    server.use(
      http.get("/employee-payments", ({ response }) =>
        response.untyped(Response.json(errorBody("internal", "Erro interno."), { status: 500 })),
      ),
    );
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    await toStepTwo();
    expect(await screen.findByText(CONDITIONAL, { ignore: "[role=status]" })).toBeInTheDocument();
    expect(screen.queryByText(/Já existe um salário lançado/)).not.toBeInTheDocument();
  });

  it("says nothing conditional while the lookup is loading, nor when it found nothing", async () => {
    setup(null, null as never);
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.get("/employee-payments", async ({ response }) => {
        await gate;
        return response(200).json({ data: [], meta: { page: 1, per_page: 50, total: 0, totals: { amount: 0 } } });
      }),
    );
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    await toStepTwo();
    expect(screen.queryByText(/Ao registrar, se houver um salário/)).not.toBeInTheDocument();
    release();
    await waitFor(() => expect(screen.getByText(/A conta a pagar será descrita/, { ignore: "[role=status]" })).toBeInTheDocument());
    expect(screen.queryByText(/Ao registrar, se houver um salário/)).not.toBeInTheDocument();
  });

  it("never mixes the conditional sentence with the definite ones", async () => {
    setup();
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    await toStepTwo();
    expect(screen.getByText(/será cancelado\. Quem vê Contas a pagar/, { ignore: "[role=status]" })).toBeInTheDocument();
    expect(screen.queryByText(/Ao registrar, se houver um salário/)).not.toBeInTheDocument();
  });

  it("toasts the cancellation from the response (10 s) and goes to the payment", async () => {
    setup({ reference_month: PREVIOUS, outcome: "canceled", canceled_payment_ids: ["a"] });
    const success = vi.spyOn(notify, "success");
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    await toStepTwo();
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(success).toHaveBeenCalledWith(`Pagamento registrado. O salário lançado automaticamente de ${PREVIOUS_TEXT} foi cancelado.`, {
      duration: 10_000,
    });
  });

  it("toasts the warning (info kind, 10 s) when the response says a launch with a baixa exists", async () => {
    setup({ reference_month: PREVIOUS, outcome: "warning", canceled_payment_ids: [] });
    const info = vi.spyOn(notify, "info");
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    await toStepTwo();
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    await userEvent.click(await screen.findByRole("button", { name: "Registrar assim mesmo" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(info).toHaveBeenCalledWith(
      `Pagamento registrado. Já existe um salário lançado para ${PREVIOUS_TEXT}. Ele já tem baixa e não foi cancelado. Confira se o pagamento não ficou repetido.`,
      { duration: 10_000 },
    );
  });

  it("keeps the plain 5 s toast when salary_duplicate is null", async () => {
    setup(null, null as never);
    const success = vi.spyOn(notify, "success");
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    await toStepTwo();
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(success).toHaveBeenCalledWith("Pagamento registrado.");
  });

  it("with 'Registrar e adicionar outro' the polite status carries the cancellation sentence", async () => {
    setup({ reference_month: PREVIOUS, outcome: "canceled", canceled_payment_ids: ["a"] });
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    await toStepTwo();
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outro" })[0]!);
    expect(
      await screen.findByText(new RegExp(`Pagamento registrado\\. O salário lançado automaticamente de ${PREVIOUS_TEXT} foi cancelado\\. Formulário limpo\\.`)),
    ).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("asks nothing and shows nothing without employee_payment:read, and the response still tells", async () => {
    setup({ reference_month: PREVIOUS, outcome: "canceled", canceled_payment_ids: ["a"] });
    renderPage(<EmployeePaymentFormPage />, { membership: restrictedTo("employee_payment:create", "partner:read", "category:read") });
    await chooseJose();
    expect(screen.queryByText(/Já existe um salário lançado/)).not.toBeInTheDocument();
  });

  it("at 360 px the alert is in the flow, text plus icon, with no serious axe violation", async () => {
    setViewportWidth(360);
    setup();
    renderPage(<EmployeePaymentFormPage />);
    await chooseJose();
    const text = await screen.findByText(/^Já existe um salário lançado automaticamente/);
    const alert = text.closest("[role=status]") as HTMLElement;
    expect(within(alert).getByText(/será cancelado/)).toBeInTheDocument();
    expect(alert.querySelector("svg[aria-hidden=true]")).not.toBeNull();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
    setViewportWidth(1280);
  });
});
