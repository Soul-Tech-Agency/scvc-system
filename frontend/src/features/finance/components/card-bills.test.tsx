import { configure, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  ACCOUNT_ID,
  CARD_BILL_ID,
  CREDIT_CARD_ID,
  aCardBill,
  aCardBillLine,
  aCardBillPayment,
  aCreditCard,
  anAccount,
} from "../test/factories";
import { renderPage, serveAccounts, serveCards } from "../test/helpers";
import { AccountsPage } from "./accounts-page";
import { CardBillPage } from "./card-bill-page";
import { CardBillsPage } from "./card-bills-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const titleReader = { membership: restrictedTo("title:read") };
const TITLE_ID = "01960000-0000-7000-8000-0000000000b1";

function serveBills(rows: components["schemas"]["CardBillData"][]) {
  server.use(
    http.get("/cards/{id}/bills", ({ response }) =>
      response(200).json({ data: rows, meta: { page: 1, per_page: 20, total: rows.length } }),
    ),
  );
}

function serveBill(detail: Partial<components["schemas"]["CardBillDetailData"]> = {}) {
  server.use(
    http.get("/card-bills/{id}", ({ response }) =>
      response(200).json({
        data: { bill: aCardBill(), lines: [aCardBillLine()], lines_restricted: false, payments: [], carries: [], ...detail },
      }),
    ),
  );
}

const rowOf = (table: HTMLElement, index: number) => within(within(table).getAllByRole("row")[index]);

describe("a card's bills", () => {
  it("lists each bill with its state, what was paid and what is open", async () => {
    serveCards([aCreditCard()]);
    serveBills([
      aCardBill(),
      aCardBill({
        id: "01960000-0000-7000-8000-0000000000c8",
        closes_on: "2026-09-25",
        due_on: "2026-10-05",
        state: "overdue",
        total: 110_000,
        credit_in: 10_000,
        paid: 40_000,
        open_amount: 60_000,
      }),
    ]);
    renderPage(<CardBillsPage cardId={CREDIT_CARD_ID} />);

    const table = await screen.findByRole("table", { name: "Lista de faturas do cartão" });
    const first = rowOf(table, 1);
    expect(first.getByRole("link", { name: "05/11/2026" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/faturas/${CARD_BILL_ID}`,
    );
    expect(first.getByText("Aberta")).toBeInTheDocument();
    expect(await first.findByText("Fatura atual")).toBeInTheDocument();
    const second = rowOf(table, 2);
    expect(second.getByText("Vencida")).toBeInTheDocument();
    expect(second.getByText("Pago R$ 400,00 de R$ 1.000,00")).toBeInTheDocument();
    expect(second.getByText("R$ 600,00")).toBeInTheDocument();
    expect(second.queryByText("Fatura atual")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Faturas Cartão Exemplo" })).toBeInTheDocument();
  });

  it("opens to a member who reads titles and not accounts", async () => {
    let cardReads = 0;
    server.use(
      http.get("/cards/{id}", ({ response }) => {
        cardReads += 1;
        return response(403).json(errorBody("forbidden", "Sem permissão."));
      }),
    );
    serveBills([aCardBill()]);
    renderPage(<CardBillsPage cardId={CREDIT_CARD_ID} />, titleReader);
    expect(await screen.findByRole("heading", { level: 1, name: "Faturas Cartão Exemplo" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Contas e caixa" })).not.toBeInTheDocument();
    expect(cardReads).toBe(0);
  });

  it("says when the card has no bill yet", async () => {
    serveCards([aCreditCard({}, { current_bill: null })]);
    serveBills([]);
    renderPage(<CardBillsPage cardId={CREDIT_CARD_ID} />);
    expect(await screen.findByText("Nenhuma fatura ainda")).toBeInTheDocument();
  });

  it("is refused without title:read, and the card shows no link to the bills", async () => {
    const accountReader = { membership: restrictedTo("account:read") };
    const { unmount } = renderPage(<CardBillsPage cardId={CREDIT_CARD_ID} />, accountReader);
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
    unmount();
    serveAccounts([anAccount()]);
    serveCards([aCreditCard()]);
    renderPage(<AccountsPage />, accountReader);
    expect(await screen.findByText("Vence em 05/11/2026")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Vence em 05/11/2026" })).not.toBeInTheDocument();
  });
});

describe("the page of one bill", () => {
  it("shows the purchases with their installment and keeps a reversed one out of the total", async () => {
    serveBill({
      bill: aCardBill({ total: 50_000, credit_in: 10_000, open_amount: 40_000 }),
      lines: [
        aCardBillLine({ title_id: TITLE_ID, installment: 2, installments: 3, amount: 40_000 }),
        aCardBillLine({ entry_id: ACCOUNT_ID, description: "Peças", amount: 9_000, reversed: true }),
        aCardBillLine({
          entry_id: CREDIT_CARD_ID,
          kind: "opening",
          description: "Já devido",
          amount: 10_000,
          occurred_on: null,
        }),
      ],
    });
    renderPage(<CardBillPage id={CARD_BILL_ID} />, titleReader);

    expect(
      await screen.findByRole("heading", { level: 1, name: "Fatura Cartão Exemplo, vence 05/11/2026" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Crédito da fatura anterior")).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Lançamentos da fatura" });
    const purchase = rowOf(table, 1);
    expect(purchase.getByRole("link", { name: "Energia" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    expect(purchase.getByText("2 de 3")).toBeInTheDocument();
    expect(rowOf(table, 2).getByText("Estornada")).toBeInTheDocument();
    expect(rowOf(table, 3).queryByText("1 de 1")).not.toBeInTheDocument();
    expect(screen.getByText("O que foi estornado continua na lista e não entra no total.")).toBeInTheDocument();
    expect(screen.getByText("Nenhum pagamento nesta fatura.")).toBeInTheDocument();
  });

  it("shows the payments, the undone one marked", async () => {
    serveBill({
      bill: aCardBill({ state: "partially_paid", paid: 40_000, open_amount: 60_000 }),
      payments: [
        aCardBillPayment({ interest: 2_000, missing_receipt: true }),
        aCardBillPayment({ id: ACCOUNT_ID, reversed: true }),
      ],
    });
    renderPage(<CardBillPage id={CARD_BILL_ID} />, titleReader);
    expect(await screen.findByText("Parcialmente paga")).toBeInTheDocument();
    expect(screen.getByText("Pago R$ 400,00 de R$ 1.000,00")).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Pagamentos da fatura" });
    expect(rowOf(table, 1).getByText("R$ 20,00")).toBeInTheDocument();
    expect(rowOf(table, 1).getByText("Sem comprovante")).toBeInTheDocument();
    expect(rowOf(table, 2).getByText("Estornado")).toBeInTheDocument();
  });

  it("shows the lines on a phone, and says when they can't be shown", async () => {
    setViewportWidth(360);
    serveBill({ lines: [aCardBillLine({ installment: 1, installments: 2 })] });
    const { unmount } = renderPage(<CardBillPage id={CARD_BILL_ID} />, titleReader);
    expect(await screen.findByText("1 de 2")).toBeInTheDocument();
    unmount();
    serveBill({ lines: null, lines_restricted: true });
    renderPage(<CardBillPage id={CARD_BILL_ID} />, titleReader);
    expect(await screen.findByText("Os lançamentos desta fatura não podem ser mostrados aqui.")).toBeInTheDocument();
  });

  it("offers to try again after an error, and says when the bill is not found", async () => {
    server.use(http.get("/card-bills/{id}", ({ response }) => response(500).json(errorBody("internal", "Falhou."))));
    const { unmount } = renderPage(<CardBillPage id={CARD_BILL_ID} />, titleReader);
    expect(await screen.findByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    unmount();
    server.use(
      http.get("/card-bills/{id}", ({ response }) => response(404).json(errorBody("not_found", "Não encontrado."))),
    );
    renderPage(<CardBillPage id={CARD_BILL_ID} />, titleReader);
    expect(await screen.findByRole("link", { name: /contas a pagar/i })).toBeInTheDocument();
  });
});
