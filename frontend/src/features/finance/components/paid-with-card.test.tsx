import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { todayInBrasilia } from "@/lib/period";
import { aPartner, aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { EMPLOYEE_ID, anEmployeePayment, serveEmployeePayments, serveEmploymentKind } from "../test/employee-payments";
import {
  ACCOUNT_ID,
  CARD_ID,
  CASH_ID,
  CREDIT_CARD_ID,
  DEBIT_CARD_ID,
  DIESEL_ID,
  INCOME_ID,
  PARTNER_ID,
  aCard,
  aCashBox,
  aCategory,
  aCreditCard,
  aDebitCard,
  aSettlement,
  aTitle,
  aTransaction,
  anAccount,
  anInputPurchase,
} from "../test/factories";
import { renderPage, serveAccounts, serveCards, serveCategories, servePartners, serveProducts } from "../test/helpers";
import { EmployeePaymentFormPage } from "./employee-payment-form";
import { InputPurchaseFormPage } from "./input-purchase-form";
import { SettlementDialog } from "./settlement-dialog";
import { TransactionFormPage } from "./transaction-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const offered = vi.hoisted(() => ({ value: true }));
vi.mock("../lib/credit-cards", () => ({
  get CREDIT_CARDS_OFFERED() {
    return offered.value;
  },
}));

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 5_000 });

const LOST = /Não recebemos a resposta do servidor/;
const credit = { account_id: CARD_ID, card_id: CREDIT_CARD_ID, installments: 3 };
const debit = { account_id: ACCOUNT_ID, card_id: DEBIT_CARD_ID };

type Sent = { key: string | null; body: Record<string, unknown> };

function capture(path: string, data: unknown, first?: () => Response) {
  const sent: Sent[] = [];
  let saved = false;
  const reply = async ({ request }: { request: Request }) => {
    sent.push({
      key: request.headers.get("Idempotency-Key"),
      body: (await request.json()) as Record<string, unknown>,
    });
    if (first && sent.length === 1) {
      const answer = first();
      saved = answer.type === "error";
      return answer;
    }
    return Response.json({ data, salary_duplicate: null }, { status: saved ? 200 : 201 });
  };
  server.use(
    http.post(path as "/transactions", async ({ request, response }) => response.untyped(await reply({ request }))),
  );
  return sent;
}

function lostWhileTheCardMoves() {
  serveCards([aCreditCard(), aDebitCard({ bank_account_id: CASH_ID, bank_account_name: "Caixa" })]);
  return HttpResponse.error();
}

async function choose(field: string, option: string) {
  await userEvent.click(await screen.findByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

const type = (field: string, text: string) => userEvent.type(screen.getByRole("textbox", { name: field }), text);
const press = (name: string) => userEvent.click(screen.getAllByRole("button", { name })[0]);

async function setInstallments(count: string) {
  const field = screen.getByRole("textbox", { name: "Parcelas no cartão" });
  await userEvent.clear(field);
  if (count) await userEvent.type(field, count);
  return field;
}

async function openExpense(card: string) {
  const view = renderPage(<TransactionFormPage />, { searchParams: "?tipo=saida" });
  await choose("Pagar com", card);
  await type("Valor", "9000");
  await type("Descrição", "Peça");
  await choose("Categoria", "Combustível");
  return view;
}

async function openPurchase(card: string) {
  const view = renderPage(<InputPurchaseFormPage />);
  await choose("Fornecedor", "Loja Exemplo");
  await choose("Categoria", "Combustível");
  await choose("Produto do item 1", "Diesel S10");
  await type("Quantidade do item 1", "2000");
  await type("Custo total do item 1", "9000");
  await userEvent.click(screen.getByRole("radio", { name: "Já foi pago" }));
  await choose("Pago com", card);
  return view;
}

async function openEmployeePayment(card: string) {
  const view = renderPage(<EmployeePaymentFormPage />);
  await choose("Funcionário", "Pessoa Exemplo");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Salário"));
  await type("Valor", "9000");
  await press("Continuar");
  await choose("Categoria", "Combustível");
  await userEvent.click(await screen.findByRole("radio", { name: "Já foi pago" }));
  await choose("Pago com", card);
  return view;
}

const FORMS = [
  { form: "a lançamento", open: openExpense, path: "/transactions", data: aTransaction(), submit: "Registrar saída" },
  {
    form: "an input purchase",
    open: openPurchase,
    path: "/input-purchases",
    data: anInputPurchase(),
    submit: "Registrar compra de insumos",
  },
  {
    form: "an employee payment",
    open: openEmployeePayment,
    path: "/employee-payments",
    data: anEmployeePayment(),
    submit: "Registrar pagamento",
  },
] as const;

const paidOf = (sent: Sent) => (sent.body.paid_from ?? sent.body) as Record<string, unknown>;

beforeEach(() => {
  resetNavigation();
  sessionStorage.clear();
  localStorage.clear();
  offered.value = true;
  serveAccounts([anAccount(), aCashBox(), aCard({ id: CARD_ID, name: "Conta do cartão", has_bills: true })]);
  serveCards([aCreditCard(), aDebitCard()]);
  serveCategories([
    aCategory({ name: "Combustível" }),
    aCategory({ id: INCOME_ID, name: "Outras receitas", kind: "income" }),
  ]);
  servePartners([
    aPartner({ id: PARTNER_ID, name: "Loja Exemplo" }),
    aPartner({ id: EMPLOYEE_ID, name: "Pessoa Exemplo", types: ["employee"] }),
  ]);
  serveProducts([aProduct({ id: DIESEL_ID, name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" })]);
  serveEmployeePayments(() => []);
  serveEmploymentKind(() => "registered");
  server.use(
    http.get("/cards/{id}/purchase-bills", ({ request, response }) => {
      const count = Number(new URL(request.url).searchParams.get("installments"));
      const bills = Array.from({ length: count }, (_, index) => ({
        installment: index + 1,
        month: `2026-0${index + 1}`,
        closes_on: `2026-0${index + 1}-25`,
        due_on: `2026-0${index + 2}-05`,
        amount: 3_000,
        paid: false,
        open_amount: 3_000,
        closed: false,
      }));
      return response(200).json({ data: { bills, refused: false, reopened: [] } });
    }),
  );
});

describe.each(FORMS)("$form", ({ open, path, data, submit }) => {
  it("is paid with a credit card in installments, after showing the bills", async () => {
    const sent = capture(path, data);
    await open("Cartão Exemplo");
    const field = await setInstallments("");
    await press(submit);
    await waitFor(() => expect(field).toHaveAccessibleDescription("Informe de 1 a 99 parcelas."));
    await setInstallments("3");
    const bills = await screen.findByRole("list", { name: "Faturas da compra" });
    expect(within(bills).getAllByRole("listitem")).toHaveLength(3);
    await press(submit);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(paidOf(sent[0])).toMatchObject(credit);
  });

  it("is paid with a debit card from its bank account, with no installments", async () => {
    const sent = capture(path, data);
    await open("Cartão da oficina");
    expect(screen.queryByRole("textbox", { name: "Parcelas no cartão" })).not.toBeInTheDocument();
    await press(submit);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(paidOf(sent[0])).toMatchObject(debit);
    expect(paidOf(sent[0])).not.toHaveProperty("installments");
  });

  it("sends the body of the first try again after a lost answer", async () => {
    const sent = capture(path, data, lostWhileTheCardMoves);
    const { queryClient } = await open("Cartão da oficina");
    await press(submit);
    await screen.findByText(LOST);
    await act(() => queryClient.invalidateQueries());
    await press(submit);
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toEqual(sent[0]);
    expect(paidOf(sent[1])).toMatchObject(debit);
  });

  it("leaves the field empty when the card chosen leaves the list", async () => {
    const sent = capture(path, data);
    const { queryClient } = await open("Cartão da oficina");
    serveCards([aCreditCard()]);
    await act(() => queryClient.invalidateQueries());
    const field = screen.getByRole("combobox", { name: /^(Pagar|Pago) com$/ });
    await waitFor(() => expect(field).toHaveTextContent("Escolha a conta ou o cartão"));
    await press(submit);
    await waitFor(() => expect(field).toHaveAccessibleDescription(/Escolha a conta/));
    expect(sent).toHaveLength(0);
  });

  it("sends the body of the first try again when the card left the list after a lost answer", async () => {
    const sent = capture(path, data, () => {
      serveCards([aDebitCard({ id: "other-card", name: "Cartão do posto" })]);
      return HttpResponse.error();
    });
    const { queryClient } = await open("Cartão Exemplo");
    await setInstallments("3");
    await press(submit);
    await screen.findByText(LOST);
    await act(() => queryClient.invalidateQueries());
    expect(screen.getByRole("combobox", { name: /^(Pagar|Pago) com$/ })).toHaveTextContent("Cartão Exemplo");
    await press(submit);
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toEqual(sent[0]);
    expect(paidOf(sent[1])).toMatchObject(credit);
  });

  it("asks for another choice with 'Registrar outro' when the card left the list", async () => {
    const message = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";
    const sent = capture(path, data, () => {
      serveCards([aCreditCard()]);
      return HttpResponse.error();
    });
    const { queryClient } = await open("Cartão da oficina");
    await press(submit);
    await screen.findByText(LOST);
    await act(() => queryClient.invalidateQueries());
    server.use(
      http.post(
        path as "/transactions",
        ({ response }) => response.untyped(Response.json(errorBody("idempotency_key_reused", message), { status: 422 })),
        { once: true },
      ),
    );
    await press(submit);
    await screen.findByText(message);
    await press("Registrar outro");
    const field = screen.getByRole("combobox", { name: /^(Pagar|Pago) com$/ });
    await waitFor(() => expect(field).toHaveAccessibleDescription(/Escolha a conta ou o cartão/));
    expect(field).toHaveTextContent("Escolha a conta ou o cartão");
    expect(sent).toHaveLength(1);
  });

  it("asks for the card again when its account changed", async () => {
    const message = "O cartão mudou de conta. Escolha o cartão de novo.";
    const sent = capture(path, data, () => {
      serveCards([aDebitCard({ bank_account_id: CASH_ID, bank_account_name: "Caixa" })]);
      return Response.json(errorBody("card_account_changed", message), { status: 409 });
    });
    await open("Cartão da oficina");
    await press(submit);
    const field = await screen.findByRole("combobox", { name: /^(Pagar|Pago) com$/ });
    await waitFor(() => expect(field).toHaveAccessibleDescription(new RegExp(message)));
    expect(field).toHaveTextContent("Escolha a conta ou o cartão");
    await userEvent.click(field);
    await userEvent.click(await screen.findByRole("option", { name: /^Cartão da oficina.*Caixa/ }));
    await press(submit);
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(paidOf(sent[1])).toMatchObject({ account_id: CASH_ID, card_id: DEBIT_CARD_ID });
  });

  it("offers only the debit cards while credit cards are off", async () => {
    offered.value = false;
    await open("Cartão da oficina");
    await userEvent.click(screen.getByRole("combobox", { name: /^(Pagar|Pago) com$/ }));
    expect(await screen.findByRole("option", { name: /^Cartão da oficina/ })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /^Cartão Exemplo/ })).not.toBeInTheDocument();
  });
});

describe("what the forms say", () => {
  it("goes from a lançamento on a credit card to the extrato of the card's account", async () => {
    capture("/transactions", aTransaction());
    await openExpense("Cartão Exemplo");
    expect(screen.queryByText(/^Saldo da conta/)).not.toBeInTheDocument();
    await press("Registrar saída");
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(expect.stringContaining(`?conta=${CARD_ID}`)));
  });

  it("asks for the account of a saída when the form had filled it by itself", async () => {
    serveAccounts([anAccount()]);
    renderPage(<TransactionFormPage />, { searchParams: "?tipo=entrada" });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Sicredi Principal"));
    await userEvent.click(screen.getByRole("radio", { name: "Saída" }));
    expect(await screen.findByRole("combobox", { name: "Pagar com" })).toHaveTextContent("Escolha a conta ou o cartão");
    await userEvent.click(screen.getByRole("radio", { name: "Entrada" }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Sicredi Principal"));
  });

  it.each(["the member picked", "of the address"])("keeps the account %s when it becomes a saída", async (origin) => {
    serveAccounts([anAccount(), aCashBox()]);
    const picked = origin === "the member picked";
    renderPage(<TransactionFormPage />, { searchParams: `?tipo=entrada${picked ? "" : `&conta=${ACCOUNT_ID}`}` });
    if (picked) await choose("Conta", "Sicredi Principal");
    await userEvent.click(screen.getByRole("radio", { name: "Saída" }));
    expect(await screen.findByRole("combobox", { name: "Pagar com" })).toHaveTextContent("Sicredi Principal");
  });

  it("says that no bank account changes in a purchase paid with a credit card", async () => {
    await openPurchase("Cartão Exemplo");
    expect(
      await screen.findByText(
        /^A conta a pagar nasce já paga com o cartão Cartão Exemplo: R\$\s90,00 entram na fatura, e nenhuma conta bancária muda agora\.$/,
      ),
    ).toBeInTheDocument();
  });

  it("offers no card for money coming in or a transfer, and clears the one chosen", async () => {
    const sent = capture("/transactions", aTransaction({ direction: "in" }));
    await openExpense("Cartão da oficina");
    await userEvent.click(screen.getByRole("radio", { name: "Entrada" }));
    const account = screen.getByRole("combobox", { name: "Conta" });
    expect(account).toHaveTextContent("Escolha a conta");
    await userEvent.click(account);
    expect(await screen.findByRole("option", { name: /^Sicredi Principal/ })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /^Cartão/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("option", { name: /^Sicredi Principal/ }));
    await choose("Categoria", "Outras receitas");
    await press("Registrar entrada");
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toMatchObject({ account_id: ACCOUNT_ID, direction: "in", occurred_on: todayInBrasilia() });
    expect(sent[0].body).not.toHaveProperty("card_id");
    await userEvent.click(screen.getByRole("radio", { name: "Transferência entre contas" }));
    await userEvent.click(screen.getByRole("combobox", { name: "Entra na conta" }));
    expect(screen.queryByRole("option", { name: /^Cartão/ })).not.toBeInTheDocument();
  });
});

describe("a baixa of a conta a receber", () => {
  it("receives on a credit card as a credit of the bill, whole", async () => {
    const sent = capture("/settlements", aSettlement());
    renderPage(<SettlementDialog open onOpenChange={() => undefined} title={aTitle({ kind: "receivable" })} />);
    await choose("Receber na conta", "Cartão Exemplo");
    expect(
      screen.getByText(
        "Este valor vira crédito na fatura de Cartão Exemplo e diminui o que há para pagar nela. Nenhum dinheiro entra em conta bancária.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Parcelas no cartão" })).not.toBeInTheDocument();
    expect(screen.getAllByText(/^Crédito em Cartão Exemplo: R\$/)[0]).toBeInTheDocument();
    await press("Dar baixa");
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toMatchObject({ account_id: CARD_ID, card_id: CREDIT_CARD_ID });
    expect(sent[0].body).not.toHaveProperty("installments");
  });
});
