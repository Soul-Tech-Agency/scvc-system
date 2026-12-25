import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { servePaymentDocuments } from "@/test/finance-documents/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  ACCOUNT_ID,
  CARD_BILL_ID,
  CASH_ID,
  EXPENSE_ID,
  aCard,
  aCardBill,
  aCardBillLine,
  aCardBillPayment,
  aCashBox,
  aCreditCard,
  aCategory,
  anAccount,
} from "../test/factories";
import { renderPage, serveAccounts, serveCards, serveCategories } from "../test/helpers";
import { CardBillPage } from "./card-bill-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Bill = components["schemas"]["CardBillData"];
type Payment = components["schemas"]["CardBillPaymentData"];

let bill: Bill;
let payments: Payment[];

beforeEach(() => {
  bill = aCardBill({ state: "closed" });
  payments = [];
  servePaymentDocuments();
  serveAccounts([anAccount(), aCashBox(), aCard()]);
  serveCards([aCreditCard()]);
  serveCategories([aCategory()]);
  server.use(
    http.get("/card-bills/{id}", ({ response }) =>
      response(200).json({ data: { bill, lines: [aCardBillLine()], lines_restricted: false, payments, carries: [] } }),
    ),
  );
});

type Sent = { body: Record<string, unknown>; key: string | null; company: string | null };

function acceptPayments(answers: (() => Response | undefined)[] = []) {
  const sent: Sent[] = [];
  server.use(
    http.post("/card-bills/{id}/payments", async ({ request, response }) => {
      sent.push({
        body: (await request.json()) as Record<string, unknown>,
        key: request.headers.get("Idempotency-Key"),
        company: request.headers.get("X-Company-Id"),
      });
      const answer = answers[sent.length - 1]?.();
      if (answer) return response.untyped(answer);
      return response(201).json({ data: aCardBillPayment() });
    }),
  );
  return sent;
}

async function openDialog() {
  await userEvent.click(await screen.findByRole("button", { name: "Pagar fatura" }));
  const dialog = within(await screen.findByRole("dialog", { name: "Pagar fatura" }));
  await waitFor(() =>
    expect(dialog.getByRole("combobox", { name: "Pagar com" })).toHaveTextContent("Sicredi Principal"),
  );
  return dialog;
}

const submit = (dialog: ReturnType<typeof within>) =>
  userEvent.click(dialog.getByRole("button", { name: "Pagar fatura" }));

describe("paying a bill", () => {
  it("suggests the card's account and the whole open amount, in the page's company, with a key", async () => {
    act(() => setActiveCompanyId("company-1"));
    const success = vi.spyOn(notify, "success");
    const sent = acceptPayments();
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    const dialog = await openDialog();
    expect(dialog.getByRole("textbox", { name: "Valor do pagamento" })).toHaveValue("1.000,00");
    act(() => setActiveCompanyId("company-2"));
    await submit(dialog);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Pagamento da fatura registrado."));
    expect(sent).toHaveLength(1);
    expect(sent[0].company).toBe("company-1");
    expect(sent[0].key).toBeTruthy();
    expect(sent[0].body).toEqual({
      account_id: ACCOUNT_ID,
      amount: 100_000,
      expected_open_amount: 100_000,
      paid_on: expect.stringMatching(/^\d{4}-\d{2}-\d{2}$/),
    });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("heading", { name: "Pagamentos" })).toHaveFocus();
  });

  it("pays part from another account, with interest in its category", async () => {
    const sent = acceptPayments();
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    const dialog = await openDialog();
    await userEvent.click(dialog.getByRole("combobox", { name: "Pagar com" }));
    expect(screen.queryByRole("option", { name: /Cartão Corporativo/ })).not.toBeInTheDocument();
    await userEvent.click(await screen.findByRole("option", { name: /Caixa da balança/ }));
    const amount = dialog.getByRole("textbox", { name: "Valor do pagamento" });
    await userEvent.clear(amount);
    await userEvent.type(amount, "40000");
    expect(dialog.getByText("Continua em aberto: R$ 600,00.")).toBeInTheDocument();
    await userEvent.type(dialog.getByRole("textbox", { name: /^Juros e multa/ }), "2000");
    await submit(dialog);
    expect(await dialog.findByText("Escolha a categoria dos juros.")).toBeInTheDocument();
    expect(sent).toHaveLength(0);

    await userEvent.click(dialog.getByRole("combobox", { name: "Categoria dos juros" }));
    await userEvent.click(await screen.findByRole("option", { name: aCategory().name }));
    await submit(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toMatchObject({
      account_id: CASH_ID,
      amount: 40_000,
      expected_open_amount: 100_000,
      interest: 2_000,
      interest_category_id: EXPENSE_ID,
    });
  });

  it("refuses more than what is open", async () => {
    const sent = acceptPayments();
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    const dialog = await openDialog();
    const amount = dialog.getByRole("textbox", { name: "Valor do pagamento" });
    await userEvent.clear(amount);
    await userEvent.type(amount, "100001");
    await submit(dialog);
    expect(await dialog.findByText("O valor passa do que falta pagar desta fatura.")).toBeInTheDocument();
    expect(sent).toHaveLength(0);
  });

  it("sends the same key and the same open amount again when the answer is lost", async () => {
    const sent = acceptPayments([() => new Response(null, { status: 502 })]);
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    const dialog = await openDialog();
    await submit(dialog);
    expect(await dialog.findByText(/Não recebemos a resposta do servidor/)).toBeInTheDocument();
    bill = aCardBill({ state: "paid", paid: 100_000, open_amount: 0 });
    await submit(dialog);
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1].key).toBe(sent[0].key);
    expect(sent[1].body).toEqual(sent[0].body);
  });

  it("asks to check when the open amount changed, and reads it again", async () => {
    const message = "O valor em aberto desta fatura mudou. Confira e tente de novo.";
    const sent = acceptPayments([() => Response.json(errorBody("conflict", message), { status: 409 })]);
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    const dialog = await openDialog();
    await submit(dialog);
    expect(await dialog.findByText(message)).toBeInTheDocument();
    bill = aCardBill({ state: "partially_paid", paid: 40_000, open_amount: 60_000 });
    await userEvent.click(dialog.getByRole("button", { name: "Atualizar" }));
    expect(await dialog.findByText("Falta pagar R$ 600,00.")).toBeInTheDocument();
    await submit(dialog);
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1].body).toMatchObject({ amount: 60_000, expected_open_amount: 60_000 });
    expect(sent[1].key).not.toBe(sent[0].key);
  });

  it("is not offered on a paid bill nor to a member who can't pay", async () => {
    payments = [aCardBillPayment()];
    const { unmount } = renderPage(<CardBillPage id={CARD_BILL_ID} />, { membership: restrictedTo("title:read") });
    expect(await screen.findByText("Fechada")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Pagar fatura" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Estornar/ })).not.toBeInTheDocument();
    unmount();
    bill = aCardBill({ state: "paid", paid: 100_000, open_amount: 0 });
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    expect(await screen.findByText("Paga")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Pagar fatura" })).not.toBeInTheDocument();
  });
});

describe("undoing a payment", () => {
  it("says what comes back and what the bill owes again", async () => {
    payments = [aCardBillPayment({ interest: 2_000 }), aCardBillPayment({ id: CASH_ID, reversed: true })];
    let undone: string | null = null;
    server.use(
      http.delete("/card-bill-payments/{id}", ({ params, response }) => {
        undone = String(params.id);
        payments = [aCardBillPayment({ reversed: true })];
        return response(204).empty();
      }),
    );
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    const buttons = await screen.findAllByRole("button", { name: "Estornar o pagamento de 04/11/2026" });
    expect(buttons).toHaveLength(1);
    await userEvent.click(buttons[0]);
    const dialog = within(await screen.findByRole("alertdialog", { name: "Estornar o pagamento de 04/11/2026?" }));
    expect(
      dialog.getByText(/R\$\s420,00 voltam para Sicredi Principal e a despesa dos juros é desfeita\. A fatura volta a dever R\$\s400,00\./),
    ).toBeInTheDocument();
    await userEvent.click(dialog.getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(undone).toBe(aCardBillPayment().id));
    expect(await screen.findByText("Estornado")).toBeInTheDocument();
  });

  it("is not offered once the card was removed", async () => {
    payments = [aCardBillPayment()];
    serveCards([]);
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    expect(await screen.findByRole("table", { name: "Pagamentos da fatura" })).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Estornar o pagamento de 04/11/2026" })).not.toBeInTheDocument(),
    );
    expect(screen.getByRole("button", { name: "Pagar fatura" })).toBeInTheDocument();
  });

  it("shows why it is refused", async () => {
    const message =
      "Desfazer este pagamento muda a fatura já conferida em 10/2026. O dono precisa reabrir o cartão nesse mês antes.";
    payments = [aCardBillPayment()];
    server.use(
      http.delete("/card-bill-payments/{id}", ({ response }) =>
        response(422).json(errorBody("card_credit_in_closed_bill", message)),
      ),
    );
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Estornar o pagamento de 04/11/2026" }));
    const dialog = within(await screen.findByRole("alertdialog"));
    await userEvent.click(dialog.getByRole("button", { name: "Estornar" }));
    expect(await dialog.findByText(message)).toBeInTheDocument();
  });
});
