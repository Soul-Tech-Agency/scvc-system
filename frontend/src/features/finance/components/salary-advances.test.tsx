import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { EMPLOYEE_PAYMENT_ID, anEmployeePayment, serveEmployeePayment } from "../test/employee-payments";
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
    serveEmployeePayment(() => payment);
    server.use(
      http.post("/employee-payments/{id}/deduct-advances", ({ response }) => {
        payment = anEmployeePayment(net);
        return response(200).json({ data: payment });
      }),
    );
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByText(/^Há vale deste mês não descontado/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Descontar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Vale descontado do salário."));
    expect(await screen.findByText("Salário bruto")).toBeInTheDocument();
    expect(screen.queryByText(/^Há vale deste mês não descontado/)).not.toBeInTheDocument();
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
