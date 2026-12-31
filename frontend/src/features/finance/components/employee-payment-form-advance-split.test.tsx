import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { choose } from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import type { AdvanceSplit } from "../api/employee-payments";
import { advanceSplitKeys, carriedAdvancesKeys } from "../api/keys";
import { EMPLOYEE_ID, anEmployeePayment, serveEmployeePayments, serveEmploymentKind } from "../test/employee-payments";
import { aCategory, anAccount } from "../test/factories";
import { renderPage, serveAccounts, serveCategories, servePartners } from "../test/helpers";
import { EmployeePaymentFormPage, advanceSplitNotice } from "./employee-payment-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const TODAY = "Este vale será descontado do salário de 12/2026, que ainda não foi pago.";
const SPLIT =
  "Este vale será descontado em mais de um mês: R$ 2.999,99 do salário de 12/2026 e R$ 800,01 do próximo salário.";
const NEXT = "Este vale será descontado a partir do próximo salário lançado automaticamente.";

const december = { month: "2026-12", amount: 299_999 };

const plain = (text: string) => text.replace(/\u00a0/g, " ");

function serveSplit(read: (amount: number) => AdvanceSplit | null) {
  const asked: URLSearchParams[] = [];
  server.use(
    http.get("/employee-payments/advance-split", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      asked.push(query);
      return response(200).json({ data: read(Number(query.get("amount"))) });
    }),
  );
  return asked;
}

async function fill(kind: string, amount: string) {
  await userEvent.click(await screen.findByRole("combobox", { name: "Funcionário" }));
  await userEvent.click(await screen.findByRole("option", { name: /^José da Silva/ }));
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Salário"));
  await choose("Tipo", kind.replace(/[()]/g, "\\$&"));
  const month = screen.getByRole("textbox", { name: /^Mês de referência/ });
  await userEvent.clear(month);
  await userEvent.type(month, "12/2026");
  await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), amount);
}

describe("how a vale will be split, before saving it (#183)", () => {
  beforeEach(() => {
    resetNavigation();
    sessionStorage.clear();
    servePartners([aPartner({ id: EMPLOYEE_ID, name: "José da Silva", types: ["employee"] })]);
    serveCategories([aCategory({ name: "Salários" })]);
    serveAccounts([anAccount()]);
    serveEmploymentKind(() => "registered");
    serveEmployeePayments((query) =>
      query.get("from_month") === "2026-12"
        ? [anEmployeePayment({ reference_month: "2026-12", origin: "scheduled_salary" })]
        : [],
    );
  });

  it("says what each salary takes and what waits, for the amount typed (AC-1)", async () => {
    const asked = serveSplit((amount) => ({ deductions: [december], waiting_amount: amount - 299_999, no_deduction_reason: null }));
    renderPage(<EmployeePaymentFormPage />);
    await fill("Adiantamento (vale)", "380000");
    expect(await screen.findByText(SPLIT)).toBeInTheDocument();
    expect(screen.queryByText(TODAY)).not.toBeInTheDocument();
    expect(Object.fromEntries(asked[asked.length - 1])).toEqual({
      employee_id: EMPLOYEE_ID,
      reference_month: "2026-12",
      amount: "380000",
    });
  });

  it("says it starts on the next salary when none launched takes it, never to settle it by hand (AC-4)", async () => {
    serveEmployeePayments(() => [
      anEmployeePayment({ reference_month: "2026-12", origin: "scheduled_salary", open_amount: 0 }),
    ]);
    serveSplit((amount) => ({ deductions: [], waiting_amount: amount, no_deduction_reason: null }));
    renderPage(<EmployeePaymentFormPage />);
    await fill("Adiantamento (vale)", "50000");
    expect(await screen.findByText(NEXT)).toBeInTheDocument();
    expect(screen.queryByText(/à mão/)).not.toBeInTheDocument();
  });

  it("keeps today's text while the vale stays in its month", async () => {
    const asked = serveSplit(() => null);
    renderPage(<EmployeePaymentFormPage />);
    await fill("Adiantamento (vale)", "380000");
    await waitFor(() => expect(asked.some((query) => query.get("amount") === "380000")).toBe(true));
    expect(await screen.findByText(TODAY)).toBeInTheDocument();
    expect(screen.queryByText(/em mais de um mês/)).not.toBeInTheDocument();
  });

  it("keeps today's text when the split can't be read", async () => {
    let refused = 0;
    server.use(
      http.get("/employee-payments/advance-split", ({ response }) => {
        refused += 1;
        return response(500).json(errorBody("internal", "Erro inesperado."));
      }),
    );
    renderPage(<EmployeePaymentFormPage />);
    await fill("Adiantamento (vale)", "380000");
    await waitFor(() => expect(refused).toBeGreaterThan(0));
    expect(await screen.findByText(TODAY)).toBeInTheDocument();
    expect(screen.queryByText("Erro inesperado.")).not.toBeInTheDocument();
  });

  it("says how a vale that goes on works, and today's help on one that stays in its month", async () => {
    serveSplit((amount) =>
      amount === 50_000 ? null : { deductions: [december], waiting_amount: 80_001, no_deduction_reason: null },
    );
    renderPage(<EmployeePaymentFormPage />);
    await fill("Adiantamento (vale)", "50000");
    expect(screen.getByText(/quando o salário é lançado automaticamente\.$/)).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "0");
    expect(await screen.findByText(/e, se não couber, dos próximos\.$/)).toBeInTheDocument();
  });

  it("never says to settle a vale by hand before knowing that it stays in its month", async () => {
    serveEmployeePayments(() => [
      anEmployeePayment({ reference_month: "2026-12", origin: "scheduled_salary", open_amount: 0 }),
    ]);
    const answers: (() => void)[] = [];
    server.use(
      http.get("/employee-payments/advance-split", async ({ response }) => {
        await new Promise<void>((resolve) => answers.push(resolve));
        return response(200).json({ data: null });
      }),
    );
    renderPage(<EmployeePaymentFormPage />);
    await fill("Adiantamento (vale)", "50000");
    await waitFor(() => expect(answers).not.toHaveLength(0));
    expect(screen.getByText("O salário de 12/2026 já tem pagamento e não muda.")).toBeInTheDocument();
    expect(screen.queryByText(/à mão/)).not.toBeInTheDocument();
    answers.forEach((answer) => answer());
    expect(await screen.findByText(/Este vale não será descontado: acerte R\$\s500,00 à mão\.$/)).toBeInTheDocument();
  });

  it("says that it couldn't check, and nothing to settle by hand, when that read fails on a paid salary", async () => {
    serveEmployeePayments(() => [
      anEmployeePayment({ reference_month: "2026-12", origin: "scheduled_salary", open_amount: 0 }),
    ]);
    server.use(
      http.get("/employee-payments/advance-split", ({ response }) =>
        response(500).json(errorBody("internal", "Erro inesperado.")),
      ),
    );
    renderPage(<EmployeePaymentFormPage />);
    await fill("Adiantamento (vale)", "50000");
    expect(
      await screen.findByText(
        "O salário de 12/2026 já tem pagamento e não muda. Não foi possível conferir se este vale passa para o próximo salário.",
      ),
    ).toBeInTheDocument();
  });

  it.each([
    ["with a vale waiting", 50_000, 1],
    ["with none", 0, 0],
  ])("tells who types a Salário what no salary typed by hand takes, %s (AC-20)", async (_, waiting, shown) => {
    const lists = serveEmployeePayments(() => [], undefined, (query) => (query.get("kind") === "advance" ? waiting : 0));
    renderPage(<EmployeePaymentFormPage />);
    await fill("Salário", "250000");
    const asked = () =>
      lists.queries.filter((query) => query.get("kind") === "advance").map((query) => Object.fromEntries(query));
    await waitFor(() =>
      expect(asked()).toContainEqual({
        employee_id: EMPLOYEE_ID,
        kind: "advance",
        status: "registered",
        to_month: "2026-12",
        per_page: "100",
      }),
    );
    const text =
      "Há R$ 500,00 de vale a descontar, que não sai de um salário lançado à mão. Digite o valor já sem ele.";
    if (shown) expect(await screen.findByText(text)).toBeInTheDocument();
    else expect(screen.queryByText(/de vale a descontar/)).not.toBeInTheDocument();
  });

  function serveRegister() {
    const saved = { count: 0 };
    server.use(
      http.post("/employee-payments", ({ response }) => {
        saved.count += 1;
        return response(201).json({ data: anEmployeePayment({ kind: "advance" }), salary_duplicate: null });
      }),
    );
    return saved;
  }

  async function toLastStep() {
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Salários"));
  }

  it("finishes saving while the split is still being read", async () => {
    const saved = serveRegister();
    let asked = 0;
    server.use(
      http.get("/employee-payments/advance-split", () => {
        asked += 1;
        return new Promise(() => undefined);
      }),
    );
    renderPage(<EmployeePaymentFormPage />);
    await fill("Adiantamento (vale)", "380000");
    await waitFor(() => expect(asked).toBeGreaterThan(0));
    await toLastStep();
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(saved.count).toBe(1);
  });

  it("takes the split off, back to today's form, when reading it again fails", async () => {
    const saved = serveRegister();
    serveSplit((amount) => ({ deductions: [december], waiting_amount: amount - 299_999, no_deduction_reason: null }));
    const { queryClient } = renderPage(<EmployeePaymentFormPage />);
    await fill("Adiantamento (vale)", "380000");
    expect(await screen.findByText(SPLIT)).toBeInTheDocument();
    server.use(
      http.get("/employee-payments/advance-split", ({ response }) =>
        response(500).json(errorBody("internal", "Erro inesperado.")),
      ),
    );
    void queryClient.invalidateQueries({ queryKey: advanceSplitKeys.split(EMPLOYEE_ID, "2026-12", 380_000) });
    expect(await screen.findByText(TODAY)).toBeInTheDocument();
    expect(screen.queryByText(SPLIT)).not.toBeInTheDocument();
    expect(screen.getByText(/quando o salário é lançado automaticamente\.$/)).toBeInTheDocument();
    await toLastStep();
    await userEvent.click(screen.getByRole("button", { name: "Registrar pagamento" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(saved.count).toBe(1);
  });

  it("takes off the vale a typed Salário doesn't take when reading it again fails", async () => {
    serveEmployeePayments(() => [], undefined, (query) => (query.get("kind") === "advance" ? 50_000 : 0));
    const { queryClient } = renderPage(<EmployeePaymentFormPage />);
    await fill("Salário", "250000");
    expect(await screen.findByText(/de vale a descontar/)).toBeInTheDocument();
    server.use(
      http.get("/employee-payments", ({ response }) => response(500).json(errorBody("internal", "Erro inesperado."))),
    );
    await queryClient.invalidateQueries({ queryKey: carriedAdvancesKeys.until(EMPLOYEE_ID, "2026-12") });
    await waitFor(() => expect(screen.queryByText(/de vale a descontar/)).not.toBeInTheDocument());
  });

  it("reads the split again for the next vale, never showing the one of before the save", async () => {
    const saved = serveRegister();
    serveSplit((amount) =>
      saved.count === 0
        ? { deductions: [december], waiting_amount: amount - 299_999, no_deduction_reason: null }
        : { deductions: [], waiting_amount: amount, no_deduction_reason: null },
    );
    renderPage(<EmployeePaymentFormPage />);
    await fill("Adiantamento (vale)", "380000");
    expect(await screen.findByText(SPLIT)).toBeInTheDocument();
    await toLastStep();
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outro" })[0]);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue(""));

    await userEvent.click(screen.getByRole("combobox", { name: "Funcionário" }));
    await userEvent.click(await screen.findByRole("option", { name: /^José da Silva/ }));
    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "380000");
    expect(screen.queryByText(SPLIT)).not.toBeInTheDocument();
    expect(await screen.findByText(NEXT)).toBeInTheDocument();
  });

  it.each([
    ["another type of payment", "Prêmio", undefined],
    [
      "who can't read the payments",
      "Adiantamento (vale)",
      restrictedTo("employee_payment:create", "partner:read", "category:read", "account:read", "employee:read"),
    ],
  ])("asks nothing for %s", async (_, kind, membership) => {
    const asked = serveSplit(() => ({ deductions: [december], waiting_amount: 80_001, no_deduction_reason: null }));
    renderPage(<EmployeePaymentFormPage />, { membership });
    await fill(kind, "380000");
    await new Promise((resolve) => setTimeout(resolve, 800));
    expect(asked).toHaveLength(0);
    expect(screen.queryByText(SPLIT)).not.toBeInTheDocument();
  });

  it.each<[string, AdvanceSplit, string]>([
    ["one salary takes it whole", { deductions: [december], waiting_amount: 0, no_deduction_reason: null }, TODAY],
    [
      "two salaries already launched",
      { deductions: [december, { month: "2027-01", amount: 80_001 }], waiting_amount: 0, no_deduction_reason: null },
      "Este vale será descontado em mais de um mês: R$ 2.999,99 do salário de 12/2026 e R$ 800,01 do salário de 01/2027.",
    ],
    [
      "more than the next salary holds",
      { deductions: [december], waiting_amount: 400_001, no_deduction_reason: null },
      "Este vale será descontado em mais de um mês: R$ 2.999,99 do salário de 12/2026 e R$ 4.000,01 dos próximos salários.",
    ],
    [
      "its month's salary has a payment",
      { deductions: [], waiting_amount: 50_000, no_deduction_reason: "salary_paid" },
      "O salário de 12/2026 já tem pagamento e não muda. Este vale será descontado do próximo salário.",
    ],
    [
      "its month's salary has a payment and the next one is launched",
      {
        deductions: [{ month: "2027-01", amount: 50_000 }],
        waiting_amount: 0,
        no_deduction_reason: "salary_paid",
      },
      "O salário de 12/2026 já tem pagamento e não muda. Este vale será descontado do salário de 01/2027, que ainda não foi pago.",
    ],
    [
      "its month has no salary and the next one takes it",
      { deductions: [{ month: "2027-01", amount: 50_000 }], waiting_amount: 0, no_deduction_reason: null },
      "Este vale será descontado do salário de 01/2027, que ainda não foi pago.",
    ],
    [
      "the month is closed",
      { deductions: [], waiting_amount: 50_000, no_deduction_reason: "month_closed" },
      "O mês está fechado e o salário de 12/2026 não muda. Este vale será descontado do próximo salário.",
    ],
    [
      "its month's salary isn't launched",
      { deductions: [], waiting_amount: 50_000, no_deduction_reason: "salary_not_launched" },
      "Este vale será descontado quando o próximo salário for lançado.",
    ],
    [
      "no salary was ever launched",
      { deductions: [], waiting_amount: 50_000, no_deduction_reason: "first_salary_not_launched" },
      "Este vale será descontado do salário de 12/2026, quando ele for lançado. O que passar vai para os próximos salários.",
    ],
    [
      "its month's salary is used up",
      { deductions: [], waiting_amount: 50_000, no_deduction_reason: "salary_used_up" },
      "O salário de 12/2026 já foi todo usado por outros descontos. Este vale será descontado do próximo salário.",
    ],
  ])("words it when %s", (_, split, text) => {
    expect(plain(advanceSplitNotice(split, "2026-12"))).toBe(text);
  });
});
