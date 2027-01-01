import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aPartner } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { choose } from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import { ACCOUNT_ID, aCategory, anAccount } from "../test/factories";
import { EMPLOYEE_ID, anEmployeePayment, serveEmployeePayments, serveEmploymentKind } from "../test/employee-payments";
import { renderPage, serveAccounts, serveCategories, servePartners } from "../test/helpers";
import { EmployeePaymentFormPage } from "./employee-payment-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

type Refusal = Partial<components["schemas"]["ErrorDetail"]>;

const monthClosed = (month: string) =>
  `O mês ${month} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.`;
const MONTH_CLOSED = monthClosed("11/2026");
const ACCOUNT_CLOSED =
  "A conta Sicredi Principal está fechada em 11/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta.";
const LATE_NOTE = "Referente a 11/2026, lançado depois do fechamento.";
const MOVED = "Mês de referência mudou para 12/2026 e a observação foi preenchida. Nada foi salvo ainda.";
const DROPPED = "A observação sobre o mês fechado foi retirada.";
const VALE_MOVED =
  "O vale conta no salário de 12/2026, não no de 11/2026. Se você digitar esse salário à mão, desconte o vale nele.";
const SALARY_STAYS = "Salário não passa para outro mês, porque trocaria o salário automático dele.";
const THIRTEENTH_STAYS =
  "13º salário não passa para outro mês: a folha usa o mês para saber se é a 1ª ou a 2ª parcela.";
const CLERK = restrictedTo(
  "employee_payment:create",
  "employee_payment:read",
  "partner:read",
  "category:read",
  "account:read",
  "employee:read",
);

function setup(refusal: Refusal) {
  sessionStorage.clear();
  servePartners([aPartner({ id: EMPLOYEE_ID, name: "José da Silva", types: ["employee"] })]);
  serveCategories([aCategory({ name: "Salários" })]);
  serveAccounts([anAccount()]);
  serveEmployeePayments(() => []);
  serveEmploymentKind(() => "registered");
  const bodies: components["schemas"]["RegisterEmployeePaymentBody"][] = [];
  let closed = true;
  server.use(
    http.post("/employee-payments", async ({ request, response }) => {
      const body = await request.json();
      bodies.push(body);
      const refuses =
        refusal.field === "reference_month" ? body.reference_month === (refusal.month ?? "2026-11") : closed;
      closed = false;
      if (!refuses) return response(201).json({ data: anEmployeePayment(), salary_duplicate: null });
      return response(422).json({
        error: { code: "period_closed", message: MONTH_CLOSED, scope: "month", month: "2026-11", ...refusal },
      });
    }),
  );
  return bodies;
}

async function retype(name: string | RegExp, value: string) {
  const field = screen.getByRole("textbox", { name });
  await userEvent.clear(field);
  await userEvent.type(field, value);
}

async function chooseEmployee() {
  await userEvent.click(await screen.findByRole("combobox", { name: "Funcionário" }));
  await userEvent.click(await screen.findByRole("option", { name: /^José da Silva/ }));
}

async function fillAndContinue(month: string | null) {
  if (month) await retype(/^Mês de referência/, month);
  await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "50000");
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  return screen.findByRole("textbox", { name: /^Observações/ });
}

async function toStepTwo(kind: string, month: string) {
  await chooseEmployee();
  const type = screen.getByRole("combobox", { name: "Tipo" });
  await waitFor(() => expect(type).toHaveTextContent("Salário"));
  await userEvent.click(type);
  await userEvent.click(await screen.findByRole("option", { name: kind }));
  return fillAndContinue(month);
}

const register = () => userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
const launchNow = () => screen.findByRole("button", { name: "Lançar em 12/2026" });
const another = () => userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outro" })[0]!);

describe("a payment of a closed month (#174)", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-10T15:00:00Z") });
  });
  afterEach(() => vi.useRealTimers());

  it("offers the current month, writes why after what was typed, and saves only on the form's button", async () => {
    const bodies = setup({ field: "reference_month" });
    const toast = vi.spyOn(notify, "error");
    renderPage(<EmployeePaymentFormPage />);
    const notes = await toStepTwo("Prêmio", "11/2026");
    await userEvent.type(notes, "Meta de vendas");
    await register();

    const alert = await screen.findByText(MONTH_CLOSED);
    await waitFor(() => expect(alert.closest("[role=alert]")).toHaveFocus());
    expect(notes).toHaveValue("Meta de vendas");
    expect(screen.queryByText(SALARY_STAYS)).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);

    await userEvent.click(await launchNow());
    await waitFor(() => expect(notes).toHaveFocus());
    expect(notes).toHaveValue(`Meta de vendas\n${LATE_NOTE}`);
    expect(screen.queryByText(MONTH_CLOSED)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Lançar em 12/2026" })).not.toBeInTheDocument();
    expect(screen.getByText(MOVED, { selector: "[role=status]" })).toBeInTheDocument();
    expect(screen.getByText(MOVED, { ignore: "[role=status]" })).toBeVisible();
    expect(screen.getByText(/descrita como “Prêmio 12\/2026”/, { ignore: "[role=status]" })).toBeInTheDocument();
    expect(bodies).toHaveLength(1);

    await register();
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(bodies[1]).toEqual({ ...bodies[0], reference_month: "2026-12", notes: `Meta de vendas\n${LATE_NOTE}` });
    expect(toast).not.toHaveBeenCalled();
  });

  it.each([
    { next: "keeps only that sentence", month: null, due: null, note: LATE_NOTE },
    { next: "keeps it when the same month is typed again", month: "12/2026", due: null, note: LATE_NOTE },
    { next: "drops it when the month changes", month: "01/2027", due: null, note: "" },
    { next: "drops it when the date changes", month: null, due: "20/12/2026", note: "" },
  ])("$next, in the payment after “Registrar e adicionar outro”", async ({ month, due, note }) => {
    const bodies = setup({ field: "reference_month" });
    renderPage(<EmployeePaymentFormPage />);
    await userEvent.type(await toStepTwo("Prêmio", "11/2026"), "Meta de vendas");
    await register();
    await userEvent.click(await launchNow());
    await another();
    expect(await screen.findByText(/Formulário limpo, menos a observação do mês fechado\./)).toBeInTheDocument();

    await chooseEmployee();
    const notes = await fillAndContinue(month);
    if (due) await retype("Vencimento", due);
    expect(notes).toHaveValue(note);
    expect(screen.queryAllByText(DROPPED, { ignore: "[role=status]" })).toHaveLength(note ? 0 : 1);
    expect(screen.queryAllByText(DROPPED, { selector: "[role=status]" })).toHaveLength(note ? 0 : 1);

    await register();
    await waitFor(() => expect(bodies).toHaveLength(3));
    expect(bodies[1].notes).toBe(`Meta de vendas\n${LATE_NOTE}`);
    expect(bodies[2].notes ?? "").toBe(note);
  });

  it("never takes it from the payment it was written for", async () => {
    setup({ field: "reference_month" });
    renderPage(<EmployeePaymentFormPage />);
    const first = await toStepTwo("Prêmio", "11/2026");
    await register();
    await userEvent.click(await launchNow());
    await retype("Vencimento", "15/12/2026");
    expect(first).toHaveValue(LATE_NOTE);

    await another();
    await chooseEmployee();
    const second = await fillAndContinue("11/2026");
    expect(second).toHaveValue("");
    await register();
    await userEvent.click(await launchNow());
    await retype("Vencimento", "20/12/2026");
    expect(second).toHaveValue(LATE_NOTE);
  });

  it.each(["Salário", "13º salário"])("takes the sentence out when the type becomes %s", async (type) => {
    setup({ field: "reference_month" });
    renderPage(<EmployeePaymentFormPage />);
    await userEvent.type(await toStepTwo("Prêmio", "11/2026"), "Meta de vendas");
    await register();
    await userEvent.click(await launchNow());

    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await choose("Tipo", type);
    expect(screen.getByText(DROPPED, { ignore: "[role=status]" })).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByRole("textbox", { name: /^Observações/ })).toHaveValue("Meta de vendas");
  });

  it("offers the month of the refusal, not the one in which the form was opened", async () => {
    vi.setSystemTime(new Date("2026-11-30T15:00:00Z"));
    setup({ field: "reference_month" });
    renderPage(<EmployeePaymentFormPage />);
    await toStepTwo("Prêmio", "11/2026");
    vi.setSystemTime(new Date("2026-12-10T15:00:00Z"));
    await register();

    await userEvent.click(await launchNow());
    expect(screen.getByText(/descrita como “Prêmio 12\/2026”/, { ignore: "[role=status]" })).toBeInTheDocument();
  });

  it.each([
    ["not launched yet", null, VALE_MOVED],
    [
      "launched and not paid",
      250_000,
      `Este vale será descontado do salário de 12/2026, que ainda não foi pago. ${VALE_MOVED}`,
    ],
    [
      "already paid",
      0,
      "O salário de 12/2026 já tem pagamento e não muda. Este vale não será descontado: acerte R$ 500,00 à mão.",
    ],
  ])("tells which salary a moved vale comes off, with the current one %s", async (_, open, text) => {
    setup({ field: "reference_month" });
    serveEmployeePayments((query) =>
      open !== null && query.get("from_month") === "2026-12"
        ? [anEmployeePayment({ reference_month: "2026-12", origin: "scheduled_salary", open_amount: open })]
        : [],
    );
    renderPage(<EmployeePaymentFormPage />);
    await toStepTwo("Adiantamento (vale)", "11/2026");
    expect(screen.queryByText(VALE_MOVED)).not.toBeInTheDocument();
    await register();
    await userEvent.click(await launchNow());

    expect(await screen.findByText(text)).toBeVisible();
  });

  it("writes the note once, and never cuts a long one", async () => {
    const bodies = setup({ field: "reference_month" });
    renderPage(<EmployeePaymentFormPage />);
    const notes = await toStepTwo("Prêmio", "11/2026");
    await userEvent.click(notes);
    await userEvent.paste("a".repeat(9_980));
    await register();
    await userEvent.click(await launchNow());

    expect(await screen.findByText("Use no máximo 10.000 caracteres.")).toBeInTheDocument();
    expect(notes).toHaveValue(`${"a".repeat(9_980)}\n${LATE_NOTE}`);
    await register();
    await waitFor(() => expect(notes).toHaveFocus());
    expect(bodies).toHaveLength(1);
  });

  it("keeps a note that already says it", async () => {
    setup({ field: "reference_month" });
    renderPage(<EmployeePaymentFormPage />);
    const notes = await toStepTwo("Prêmio", "11/2026");
    await userEvent.type(notes, LATE_NOTE);
    await register();
    await userEvent.click(await launchNow());
    await waitFor(() => expect(notes).toHaveFocus());
    expect(notes).toHaveValue(LATE_NOTE);
  });

  it.each([
    ["a Salário", "Salário", "11/2026", "2026-11", "reference_month", SALARY_STAYS],
    ["a 13º", "13º salário", "11/2026", "2026-11", "reference_month", THIRTEENTH_STAYS],
    ["a 13º of the current month", "13º salário", "12/2026", "2026-12", "reference_month", THIRTEENTH_STAYS],
    ["the current month", "Prêmio", "12/2026", "2026-12", "reference_month", null],
    ["an older server, which doesn't say the field", "Prêmio", "11/2026", "2026-11", null, null],
  ])("doesn't offer another month for %s", async (_, kind, typed, month, field, reason) => {
    setup({ field, month, message: monthClosed(typed) });
    renderPage(<EmployeePaymentFormPage />);
    await toStepTwo(kind, typed);
    await register();

    expect(await screen.findByText(monthClosed(typed))).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Lançar em/ })).not.toBeInTheDocument();
    expect(screen.queryAllByText(/não passa para/).map((each) => each.textContent)).toEqual(reason ? [reason] : []);
  });

  it("doesn't move a 13º of December to January", async () => {
    vi.setSystemTime(new Date("2027-01-10T15:00:00Z"));
    setup({ field: "reference_month", month: "2026-12", message: monthClosed("12/2026") });
    renderPage(<EmployeePaymentFormPage />);
    await toStepTwo("13º salário", "12/2026");
    await register();

    expect(await screen.findByText(THIRTEENTH_STAYS)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Lançar em/ })).not.toBeInTheDocument();
  });

  it("says it under Vencimento when the bill is due in the closed month", async () => {
    setup({ field: "due_on" });
    renderPage(<EmployeePaymentFormPage />);
    await toStepTwo("Prêmio", "12/2026");
    const field = screen.getByRole("textbox", { name: "Vencimento" });
    await userEvent.clear(field);
    await userEvent.type(field, "28/11/2026");
    await register();

    await waitFor(() => expect(field).toHaveAccessibleDescription(`${MONTH_CLOSED} Ir para o fechamento`));
    await waitFor(() => expect(field).toHaveFocus());
    expect(screen.queryByRole("button", { name: /^Lançar em/ })).not.toBeInTheDocument();

    await userEvent.clear(field);
    await userEvent.type(field, "15/12/2026");
    await waitFor(() => expect(field).toHaveAccessibleDescription(""));
    expect(screen.queryByRole("link", { name: "Ir para o fechamento" })).not.toBeInTheDocument();
  });

  it("says it under Data do pagamento when the account is closed on that day", async () => {
    setup({ field: "paid_from.settled_on", scope: "account", account_id: ACCOUNT_ID, message: ACCOUNT_CLOSED });
    renderPage(<EmployeePaymentFormPage />);
    await toStepTwo("Prêmio", "12/2026");
    await userEvent.click(screen.getByRole("radio", { name: "Já foi pago" }));
    const account = await screen.findByRole("combobox", { name: "Pago com a conta" });
    await waitFor(() => expect(account).toHaveTextContent("Sicredi Principal"));
    const field = screen.getByRole("textbox", { name: "Data do pagamento" });
    await userEvent.clear(field);
    await userEvent.type(field, "28/11/2026");
    await register();

    await waitFor(() => expect(field).toHaveAccessibleDescription(`${ACCOUNT_CLOSED} Ir para o fechamento`));
    await waitFor(() => expect(field).toHaveFocus());
    expect(screen.queryByRole("button", { name: /^Lançar em/ })).not.toBeInTheDocument();
  });

  it("stops saying that the account is closed when another one is chosen", async () => {
    setup({ field: "paid_from.settled_on", scope: "account", account_id: ACCOUNT_ID, message: ACCOUNT_CLOSED });
    serveAccounts([anAccount(), anAccount({ id: "01960000-0000-7000-8000-0000000000a9", name: "Caixa da loja" })]);
    renderPage(<EmployeePaymentFormPage />);
    await toStepTwo("Prêmio", "12/2026");
    await userEvent.click(screen.getByRole("radio", { name: "Já foi pago" }));
    await choose("Pago com a conta", "Sicredi Principal");
    await register();
    const field = screen.getByRole("textbox", { name: "Data do pagamento" });
    await waitFor(() => expect(field).toHaveAccessibleDescription(`${ACCOUNT_CLOSED} Ir para o fechamento`));

    await choose("Pago com a conta", "Caixa da loja");
    expect(field).toHaveAccessibleDescription("");
  });

  it.each([
    ["the owner goes to the month's close", undefined, ["/financeiro/fechamento/2026-11"]],
    ["who can't reopen it gets no link", CLERK, []],
  ])("%s", async (_, membership, links) => {
    setup({ field: "reference_month" });
    renderPage(<EmployeePaymentFormPage />, { membership });
    await toStepTwo("Prêmio", "11/2026");
    await register();

    expect(await screen.findByText(MONTH_CLOSED)).toBeInTheDocument();
    const found = screen.queryAllByRole("link", { name: "Ir para o fechamento" });
    expect(found.map((link) => link.getAttribute("href"))).toEqual(links);
  });
});
