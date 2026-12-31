import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { EMPLOYEE_PAYMENT_ID, aDailyWage, anEmployeePayment, serveEmployeePayment } from "../test/employee-payments";
import { renderPage } from "../test/helpers";
import { EmployeePaymentPage } from "./employee-payment-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

describe("EmployeePaymentPage", () => {
  it("shows a registered salary and where its conta stands", async () => {
    serveEmployeePayment(() => anEmployeePayment());
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Pagamento a José da Silva" })).toBeInTheDocument();
    expect(screen.getByText("Salário · 09/2026")).toBeInTheDocument();
    expect(plain(screen.getByText(/a pagar a José da Silva/))).toBe("R$ 2.500,00 a pagar a José da Silva, vence em 05/10/2026.");
    expect(screen.getByRole("heading", { name: "A conta a pagar" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("shows the days and the value of a day of a Diária", async () => {
    serveEmployeePayment(() => aDailyWage());
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByText("Diárias · 09/2026 (4,5 dias)")).toBeInTheDocument();
    expect(screen.getByText("4,5 dias")).toBeInTheDocument();
    expect(screen.getByText("Valor de um dia").nextElementSibling?.textContent?.replace(/ /g, " ")).toBe("R$ 100,00");
    expect(screen.getByText("A conta a pagar tem baixa. Estorne a baixa antes de cancelar o pagamento.")).toBeInTheDocument();
  });

  it("sends who can't reverse a baixa to who can", async () => {
    serveEmployeePayment(() => aDailyWage());
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />, { membership: restrictedTo("employee_payment:read") });
    expect(
      await screen.findByText(
        "A conta a pagar tem baixa. Peça a quem pode estornar a baixa antes de cancelar o pagamento.",
      ),
    ).toBeInTheDocument();
  });

  it("cancels the payment and reads it again", async () => {
    const success = vi.spyOn(notify, "success");
    let payment = anEmployeePayment();
    serveEmployeePayment(() => payment);
    server.use(
      http.post("/employee-payments/{id}/cancel", ({ response }) => {
        payment = anEmployeePayment({ status: "canceled", title_id: null, title_status: null, open_amount: null });
        return response(200).json({ data: payment });
      }),
    );
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar pagamento" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Cancelar o pagamento de Salário de José da Silva?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pagamento" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Pagamento cancelado."));
    expect(await screen.findByText("Este pagamento foi cancelado e não gera conta a pagar.")).toBeInTheDocument();
    expect(screen.getByText("Nada a corrigir: este pagamento não vale.")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "A conta a pagar" })).not.toBeInTheDocument();
  });

  it("tells an already canceled payment apart", async () => {
    const info = vi.spyOn(notify, "info");
    serveEmployeePayment(() => anEmployeePayment());
    server.use(
      http.post("/employee-payments/{id}/cancel", ({ response }) =>
        response(422).json({ error: { code: "invalid", message: "Este pagamento já foi cancelado.", field: "status" } }),
      ),
    );
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar pagamento" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Cancelar pagamento" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith("Esse pagamento já tinha sido cancelado."));
  });

  it("shows the not-found state", async () => {
    server.use(
      http.get("/employee-payments/{id}", ({ response }) =>
        response(404).json({ error: { code: "not_found", message: "Registro não encontrado.", field: null } }),
      ),
    );
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />);
    expect(await screen.findByRole("link", { name: "Voltar para pagamentos a funcionários" })).toBeInTheDocument();
  });

  it("sends who can't register the payment again to who can", async () => {
    serveEmployeePayment(() => anEmployeePayment());
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />, {
      membership: restrictedTo("employee_payment:read", "employee_payment:delete"),
    });
    expect(
      await screen.findByText(
        "Se o valor, o tipo ou o mês estiverem errados, peça a quem pode cancelar e registrar de novo. Só o vencimento pode ser mudado direto na conta a pagar.",
      ),
    ).toBeInTheDocument();
  });

  it("hides canceling without employee_payment:delete", async () => {
    serveEmployeePayment(() => anEmployeePayment());
    renderPage(<EmployeePaymentPage id={EMPLOYEE_PAYMENT_ID} />, { membership: restrictedTo("employee_payment:read") });
    await screen.findByRole("heading", { level: 1, name: "Pagamento a José da Silva" });
    expect(screen.queryByRole("button", { name: "Cancelar pagamento" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver a conta a pagar" })).not.toBeInTheDocument();
  });
});
