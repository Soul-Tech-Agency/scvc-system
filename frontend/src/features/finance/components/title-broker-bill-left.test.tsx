import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { LONG_TOAST_DURATION, notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { BROKERAGE_ID, PARTNER_ID, TITLE_ID, aSettlement, aTitle, anInstallment } from "../test/factories";
import { giveReason, renderPage } from "../test/helpers";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const LEFT = "Pagamento estornado. A conta do corretor saiu, porque a carga foi desfeita e nada mais é devido.";
const LEFT_UNPAID = "A conta do corretor saiu, porque a carga foi desfeita e nada mais é devido.";
const REFUSED =
  "O corretor já recebeu a comissão de uma carga que foi desfeita. Sem esta baixa, a conta dele diminui e não aceita o mesmo valor de novo. Se a carga vai ser lançada de novo, lance antes e corrija depois. Se não, use Estornar e registre só o que ainda falta pagar. Nada foi estornado.";
const PAYER = restrictedTo("title:read", "settlement:create", "settlement:delete", "account:read");

type TitleDetail = ReturnType<typeof aTitle>;

function brokerBill(overrides: Partial<TitleDetail> = {}): TitleDetail {
  return aTitle({
    description: "Comissão de corretagem: contrato de venda de Soja (Soja 2025/26)",
    origin: "brokerage",
    origin_id: BROKERAGE_ID,
    amount: 5_000,
    settled_amount: 5_000,
    open_amount: 0,
    status: "settled",
    has_settlements: true,
    installments: [anInstallment({ amount: 5_000, settled: 5_000, open: 0, status: "settled" })],
    settlements: [aSettlement({ amount: 5_000, net: 5_000 })],
    ...overrides,
  });
}

const UNPAID: Partial<TitleDetail> = {
  settled_amount: 0,
  open_amount: 5_000,
  status: "open",
  has_settlements: false,
  installments: [anInstallment({ amount: 5_000, open: 5_000 })],
  settlements: [],
};

async function show(title: TitleDetail) {
  const bill = { left: false };
  server.use(
    http.get("/titles/{id}", ({ response }) => {
      if (bill.left) return response(404).json(errorBody("not_found", "Registro não encontrado."));
      return response(200).json({ data: title });
    }),
  );
  const { queryClient } = renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: PAYER });
  await screen.findByRole("heading", { level: 1, name: title.description });
  return { bill, queryClient };
}

beforeEach(() => {
  resetNavigation();
});

describe("the bill of a broker whose load was undone", () => {
  it("leaves for the list, saying why, when its payment is reversed", async () => {
    const success = vi.spyOn(notify, "success");
    const { bill } = await show(brokerBill());
    server.use(
      http.delete("/settlements/{id}", ({ response }) => {
        bill.left = true;
        return response(200).json({ data: aSettlement() });
      }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Estornar a baixa de 13/11/2026" }));
    await giveReason();
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Estornar baixa" }));
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/financeiro/contas-a-pagar"));
    expect(router.replace).toHaveBeenCalledTimes(1);
    expect(success).toHaveBeenCalledWith(LEFT, { duration: LONG_TOAST_DURATION });
    expect(screen.queryByRole("heading", { name: "Registro não encontrado" })).not.toBeInTheDocument();
  });

  it("speaks of no payment when it was only marked to refund another person", async () => {
    const success = vi.spyOn(notify, "success");
    const reimbursement = { partner_id: PARTNER_ID, partner_name: "Pessoa Exemplo", paid_on: "2026-11-10" };
    const { bill, queryClient } = await show(
      brokerBill({ ...UNPAID, installments: [anInstallment({ amount: 5_000, open: 5_000, reimbursement })] }),
    );
    bill.left = true;
    await act(() => queryClient.invalidateQueries());
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/financeiro/contas-a-pagar"));
    expect(success).toHaveBeenCalledWith(LEFT_UNPAID, { duration: LONG_TOAST_DURATION });
  });

  it.each([
    ["a broker's bill without a payment", brokerBill(UNPAID)],
    ["a paid bill of something else", brokerBill({ origin: "manual", origin_id: null })],
  ])("keeps the not-found page for %s", async (_, title) => {
    const { bill, queryClient } = await show(title);
    bill.left = true;
    await act(() => queryClient.invalidateQueries());
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("keeps the window and the reason when the payment can't be corrected", async () => {
    await show(brokerBill());
    server.use(
      http.delete("/settlements/{id}", ({ response }) =>
        response(422).json(errorBody("correction_of_undone_operation", REFUSED)),
      ),
    );
    await userEvent.click(screen.getByRole("button", { name: "Corrigir a baixa de 13/11/2026" }));
    await giveReason("Data errada");
    const dialog = screen.getByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar e lançar de novo" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(REFUSED);
    expect(within(dialog).getByRole("textbox", { name: "Motivo do estorno" })).toHaveValue("Data errada");
    expect(router.replace).not.toHaveBeenCalled();
  });
});
