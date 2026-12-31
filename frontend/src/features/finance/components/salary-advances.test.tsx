import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { carriedAdvancesKeys } from "../api/keys";
import {
  EMPLOYEE_ID,
  EMPLOYEE_PAYMENT_ID,
  anEmployeePayment,
  serveEmployeePayment,
  serveEmployeePayments,
} from "../test/employee-payments";
import { TITLE_ID, aTitle } from "../test/factories";
import { renderPage, serveTitle } from "../test/helpers";
import { EmployeePaymentPage } from "./employee-payment-page";
import { advanceByHandNotice, advanceDeductedNotice } from "./employee-payment-form";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

function valueOf(label: string): string {
  return (screen.getByText(label).nextElementSibling?.textContent ?? "").replace(/\u00a0/g, " ").replace("−", "-");
}

const net = { origin: "scheduled_salary", amount: 250_000, gross_amount: 300_000, open_amount: 250_000 };

describe("the vale taken off the salary", () => {
  it("shows the gross, the vale and what is left on the payment", async () => {
    serveEmployeePayment(() => anEmployeePayment(net));
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByText("Salário bruto")).toBeInTheDocument();
    expect(valueOf("Salário bruto")).toBe("R$ 3.000,00");
    expect(valueOf("Vale")).toBe("-R$ 500,00");
    expect(valueOf("Valor")).toBe("R$ 2.500,00");
  });

  it("shows the lines on the conta only to who reads the payments", async () => {
    serveEmployeePayment(() => anEmployeePayment(net));
    serveTitle(() => aTitle({ origin: "employee_payment", origin_id: EMPLOYEE_PAYMENT_ID, amount: 250_000 }));
    const owner = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText("Salário bruto")).toBeInTheDocument();
    owner.unmount();

    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    await screen.findAllByText("Em aberto");
    expect(screen.queryByText("Salário bruto")).not.toBeInTheDocument();
  });

  it("deducts the vale of a salary launched before the rule when asked", async () => {
    const success = vi.spyOn(notify, "success");
    let payment = anEmployeePayment({ origin: "scheduled_salary", undeducted_advances: 50_000 });
    serveEmployeePayments(() => []);
    serveEmployeePayment(() => payment);
    server.use(
      http.post("/employee-payments/{id}/deduct-advances", ({ response }) => {
        payment = anEmployeePayment(net);
        return response(200).json({ data: payment });
      }),
    );
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByText(/^Há vale não descontado: R\$/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Descontar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Vale descontado do salário."));
    expect(await screen.findByText("Salário bruto")).toBeInTheDocument();
    expect(screen.queryByText(/^Há vale não descontado: R\$/)).not.toBeInTheDocument();
  });

  it("offers no button on a salary with a payment and tells what to settle by hand", async () => {
    serveEmployeePayment(() =>
      anEmployeePayment({ origin: "scheduled_salary", undeducted_advances: 50_000, title_has_settlements: true }),
    );
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByText(/O salário já tem pagamento e não muda: acerte esse valor à mão\.$/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Descontar" })).not.toBeInTheDocument();
  });

  it("shows what a vale passed of the salary", async () => {
    serveEmployeePayment(() => anEmployeePayment({ kind: "advance", amount: 350_000, deducted_amount: 299_999 }));
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByText(/deste vale passaram do salário do mês e não foram descontados/)).toHaveTextContent(/500,01/);
  });

  it("tells in the form whether the vale comes off or is settled by hand", () => {
    expect(advanceDeductedNotice("2026-11")).toBe("Este vale será descontado do salário de 11/2026, que ainda não foi pago.");
    expect(advanceByHandNotice("2026-11", 50_000).replace(/\u00a0/g, " ")).toBe(
      "O salário de 11/2026 já tem pagamento e não muda. Este vale não será descontado: acerte R$ 500,00 à mão.",
    );
  });
});

const plainText = (element: Element) => (element.textContent ?? "").replace(/\u00a0/g, " ");

const december = { salary_id: "december", month: "2026-12", amount: 299_999, paid: true };
const january = { salary_id: "january", month: "2027-01", amount: 80_001, paid: false };

function aVale(
  carry: Partial<NonNullable<ReturnType<typeof anEmployeePayment>["advance_carry"]>>,
  overrides: Parameters<typeof anEmployeePayment>[0] = {},
) {
  return anEmployeePayment({
    kind: "advance",
    reference_month: "2026-12",
    amount: 380_000,
    deducted_amount: 299_999,
    advance_carry: { deductions: [december], waiting_amount: 0, stopped_by_month: null, ...carry },
    ...overrides,
  });
}

describe("a vale that goes on to other months (#183)", () => {
  it("says what each salary took, with its link, and what is still to come off", async () => {
    serveEmployeePayment(() => aVale({ waiting_amount: 80_001 }));
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByText("Falta descontar: R$ 800,01, do próximo salário.")).toBeInTheDocument();
    expect(valueOf("Descontado do salário de 12/2026")).toBe("R$ 2.999,99");
    expect(screen.getByRole("link", { name: "Ver o salário de 12/2026" })).toHaveAttribute(
      "href",
      "/financeiro/pagamentos-a-funcionarios/december",
    );
    expect(screen.queryByText(/Decida com o funcionário/)).not.toBeInTheDocument();
    expect(screen.queryByText("Descontado do salário")).not.toBeInTheDocument();
  });

  it.each([
    ["more than a salary took", [december], "Falta descontar: R$ 6.000,00, dos próximos salários."],
    ["no salary took any", [], "Falta descontar: R$ 6.000,00, a partir do próximo salário."],
  ])("doesn't promise a single salary when %s", async (_, deductions, text) => {
    serveEmployeePayment(() => aVale({ deductions, waiting_amount: 600_000 }));
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it.each([
    [
      "stopped by a salary typed by hand",
      aVale({ waiting_amount: 80_001, stopped_by_month: "2027-01" }),
      "O salário de 01/2027 foi lançado à mão. Os R$ 800,01 que faltavam não serão descontados de outro mês: confira se já saíram dele.",
    ],
    [
      "canceled with one salary paid",
      aVale({}, { status: "canceled" }),
      "R$ 2.999,99 foram descontados do salário de 12/2026, que já foi pago e não muda. Acerte esse valor com o funcionário.",
    ],
    [
      "canceled with two salaries paid",
      aVale({ deductions: [december, { ...january, paid: true }] }, { status: "canceled" }),
      "Foram descontados R$ 2.999,99 do salário de 12/2026 e R$ 800,01 do salário de 01/2027, que já foram pagos e não mudam. Acerte esses valores com o funcionário.",
    ],
    [
      "canceled with a salary of a closed month",
      aVale({ deductions: [{ ...december, paid: false, month_closed: true }, january] }, { status: "canceled" }),
      "R$ 2.999,99 foram descontados do salário de 12/2026, que está em mês fechado e não muda. Acerte esse valor com o funcionário.",
    ],
    [
      "canceled with one salary paid and one of a closed month",
      aVale({ deductions: [december, { ...january, month_closed: true }] }, { status: "canceled" }),
      "Foram descontados R$ 2.999,99 do salário de 12/2026 e R$ 800,01 do salário de 01/2027, que já foram pagos ou estão em mês fechado e não mudam. Acerte esses valores com o funcionário.",
    ],
  ])("says what to do with a vale %s", async (_, vale, text) => {
    serveEmployeePayment(() => vale);
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByText(/^Falta descontar/)).not.toBeInTheDocument();
  });

  const twoMonths = anEmployeePayment({
    origin: "scheduled_salary",
    reference_month: "2027-01",
    gross_amount: 300_000,
    amount: 169_999,
    advances_from_other_months: [{ advance_id: "vale", month: "2026-12", amount: 80_001 }],
  });

  it("shows on the salary and on its conta one line for each month a vale came from", async () => {
    serveEmployeePayment(() => twoMonths);
    serveTitle(() => aTitle({ origin: "employee_payment", origin_id: EMPLOYEE_PAYMENT_ID, amount: 169_999 }));
    const salary = renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByText("Vale de 12/2026")).toBeInTheDocument();
    expect(valueOf("Vale de 12/2026")).toBe("-R$ 800,01");
    expect(valueOf("Vale de 01/2027")).toBe("-R$ 500,00");
    expect(screen.queryByText("Vale")).not.toBeInTheDocument();
    salary.unmount();

    const bill = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText("Vale de 12/2026")).toBeInTheDocument();
    bill.unmount();

    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    await screen.findAllByText("Em aberto");
    expect(screen.queryByText("Vale de 12/2026")).not.toBeInTheDocument();
  });

  it("says that what waits is a single amount, not one more debt on each open salary", async () => {
    const lists = serveEmployeePayments(() => [], undefined, () => 80_001);
    serveEmployeePayment(() => anEmployeePayment({ origin: "scheduled_salary", undeducted_advances: 80_001 }));
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(
      await screen.findByText(
        "Há vale não descontado: R$ 800,01. É um valor só, mesmo que apareça em outro salário deste funcionário: ele sai uma vez, do salário mais antigo que ainda pode mudar.",
      ),
    ).toBeInTheDocument();
    expect(lists.queries[0].get("employee_id")).toBe(EMPLOYEE_ID);
    expect(lists.queries[0].get("to_month")).toBe("2026-09");
  });

  it("stops saying that something waits when reading it again fails", async () => {
    serveEmployeePayments(() => [], undefined, () => 80_001);
    serveEmployeePayment(() => anEmployeePayment({ origin: "scheduled_salary", undeducted_advances: 80_001 }));
    const { queryClient } = renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByText(/É um valor só/)).toBeInTheDocument();
    server.use(
      http.get("/employee-payments", ({ response }) => response(500).json(errorBody("internal", "Erro inesperado."))),
    );
    await queryClient.invalidateQueries({ queryKey: carriedAdvancesKeys.until(EMPLOYEE_ID, "2026-09") });
    expect(await screen.findByText("Há vale não descontado: R$ 800,01.")).toBeInTheDocument();
  });

  it("names, before canceling, the months that change and the ones that don't (AC-10)", async () => {
    let vale = aVale({ waiting_amount: 80_001 });
    serveEmployeePayment(() => vale);
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    const open = await screen.findByRole("button", { name: "Cancelar pagamento" });
    vale = aVale({
      deductions: [
        { salary_id: "november", month: "2026-11", amount: 10_000, paid: false, month_closed: true },
        december,
        january,
      ],
    });
    await userEvent.click(open);
    const dialog = await screen.findByRole("alertdialog");
    const rows = (name: string) =>
      within(within(dialog).getByRole("list", { name })).getAllByRole("listitem").map(plainText);
    await waitFor(() => expect(rows("Muda")).toEqual(["01/2027: R$ 800,01 voltam para o salário"]));
    expect(rows("Não muda")).toEqual([
      "11/2026, mês fechado: R$ 100,00 a acertar com o funcionário",
      "12/2026, já pago: R$ 2.999,99 a acertar com o funcionário",
    ]);
    expect(within(dialog).queryByText(/Se este vale foi descontado/)).not.toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Cancelar pagamento" })).toBeEnabled();
  });

  it("waits for the months before letting cancel, and reads them again after a failure", async () => {
    let answer = 0;
    server.use(
      http.get("/employee-payments/{id}", ({ response }) => {
        answer += 1;
        return answer === 2
          ? response(500).json(errorBody("internal", "Erro inesperado."))
          : response(200).json({ data: aVale({}) });
      }),
    );
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar pagamento" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(await within(dialog).findByText("Não foi possível ver os meses deste vale.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Cancelar pagamento" })).toBeDisabled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(dialog).findByRole("list", { name: "Não muda" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Cancelar pagamento" })).toBeEnabled();
  });

  it("keeps today's sentence in the cancel window of a vale that stays in its month", async () => {
    serveEmployeePayment(() => anEmployeePayment({ kind: "advance", amount: 50_000, deducted_amount: 50_000 }));
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar pagamento" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText(/Se este vale foi descontado do salário do mês/)).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Cancelar pagamento" })).toBeEnabled();
    expect(valueOf("Descontado do salário")).toBe("R$ 500,00");
  });
});
