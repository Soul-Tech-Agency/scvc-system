import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";
import { resetNavigation } from "@/test/navigation";

import { CardBillPage } from "../../components/card-bill-page";
import { ReverseSettlementDialog, SettlementDialog } from "../../components/settlement-dialog";
import { TitlePage } from "../../components/title-page";
import { TransactionsPage } from "../../components/transactions-page";
import {
  CARD_BILL_ID,
  CARD_ID,
  TITLE_ID,
  aCard,
  aCardBill,
  aCardBillLine,
  aCreditCard,
  aSettlement,
  aTitle,
  aTransaction,
  anAccount,
} from "../../test/factories";
import { giveReason, renderPage, serveAccounts, serveCards, serveTitle, serveTransactions } from "../../test/helpers";
import {
  CREDIT_OFFER,
  LINK_ID,
  OFFERED_ID,
  PAYMENT_ID,
  aCardPayment,
  aLink,
  failure,
  serveLinks,
  serveOffered,
} from "../test/serve";
import { SharedAccountsPage } from "./shared-accounts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const offered = vi.hoisted(() => ({ value: true }));
vi.mock("../../lib/credit-cards", () => ({
  get CREDIT_CARDS_OFFERED() {
    return offered.value;
  },
}));

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

type Sent = { key: string | null; company: string | null; body: Record<string, unknown> };

const PAYER = "Cerealista Exemplo";
const SETTLEMENT = aSettlement({
  account_id: null,
  account_name: null,
  kind: "intercompany",
  amount: 120_000,
  net: 120_000,
  settled_on: "2026-10-20",
  intercompany: { payment_id: PAYMENT_ID, account_name: "Cartão Exemplo", company_name: "Fazenda Modelo" },
});

function Opener() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Abrir
      </button>
      <SettlementDialog open={open} onOpenChange={setOpen} title={aTitle()} />
    </>
  );
}

async function openDialog() {
  const view = renderPage(<Opener />);
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  return { ...view, dialog: await screen.findByRole("dialog", { name: /^Dar baixa em/ }) };
}

const picker = (dialog: HTMLElement) => within(dialog).getByRole("combobox", { name: "Pagar com" });
const give = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

async function pick(dialog: HTMLElement, option: RegExp) {
  await userEvent.click(picker(dialog));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

async function installments(dialog: HTMLElement, count: string) {
  const field = within(dialog).getByRole("textbox", { name: "Parcelas no cartão" });
  await userEvent.clear(field);
  if (count) await userEvent.type(field, count);
  return field;
}

function capture(...answers: ((sent: Sent) => Response)[]) {
  const sent: Sent[] = [];
  server.use(
    http.post("/intercompany-payments", async ({ request, response }) => {
      const one = {
        key: request.headers.get("Idempotency-Key"),
        company: request.headers.get("X-Company-Id"),
        body: (await request.json()) as Record<string, unknown>,
      };
      sent.push(one);
      const answer = answers[sent.length - 1];
      return response.untyped(answer ? answer(one) : Response.json({ data: aCardPayment() }, { status: 201 }));
    }),
  );
  return sent;
}

beforeEach(() => {
  resetNavigation();
  sessionStorage.clear();
  localStorage.clear();
  offered.value = true;
  serveAccounts([anAccount()]);
  serveCards([]);
  serveOffered([CREDIT_OFFER]);
  serveTitle(() => aTitle());
});

describe("paying with another company's credit card", () => {
  it("says what it is, asks for the installments and sends them", async () => {
    const sent = capture();
    const bills = vi.fn();
    server.use(
      http.get("/cards/{id}/purchase-bills", ({ response }) => {
        bills();
        return response(200).json({ data: { bills: [], refused: false, reopened: [] } });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const { dialog } = await openDialog();
    await userEvent.click(picker(dialog));
    const option = await screen.findByRole("option", { name: /^Cartão Exemplo/ });
    expect(option).toHaveTextContent("Fazenda Modelo · Cartão de crédito");
    expect(option).not.toHaveTextContent("R$");
    await userEvent.click(option);

    expect(within(dialog).getByText("Cartão de outra companhia")).toBeInTheDocument();
    expect(picker(dialog)).toHaveAccessibleDescription(
      /A compra entra no cartão Cartão Exemplo da Fazenda Modelo\. Esta companhia fica devendo R\$\s1\.840,00 à Fazenda Modelo, com vencimento na data da baixa\./,
    );
    const field = await installments(dialog, "");
    await give(dialog);
    await waitFor(() => expect(field).toHaveAccessibleDescription("Informe de 1 a 99 parcelas."));
    await installments(dialog, "3");
    expect(
      within(dialog).getAllByText(/^Compra no Cartão Exemplo da Fazenda Modelo: R\$\s1\.840,00, em 3 parcelas$/)[0],
    ).toBeInTheDocument();
    await give(dialog);

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Baixa registrada. A conta a pagar à Fazenda Modelo foi criada."),
    );
    expect(sent[0].body).toEqual({
      title_id: TITLE_ID,
      installment_number: 1,
      account_id: OFFERED_ID,
      amount: 184_000,
      interest: 0,
      discount: 0,
      settled_on: todayInBrasilia(),
      installments: 3,
      version: 3,
    });
    expect(bills).not.toHaveBeenCalled();
  });

  it("drops the installments when the choice is not a credit card", async () => {
    const { dialog } = await openDialog();
    await pick(dialog, /^Cartão Exemplo/);
    await installments(dialog, "3");
    await pick(dialog, /^Sicredi Principal/);
    expect(within(dialog).queryByRole("textbox", { name: "Parcelas no cartão" })).not.toBeInTheDocument();
    await pick(dialog, /^Cartão Exemplo/);
    expect(within(dialog).getByRole("textbox", { name: "Parcelas no cartão" })).toHaveValue("1");
  });

  it("sends the first body again after a lost answer, also when the offer ended", async () => {
    const sent = capture(
      () => {
        serveOffered([]);
        return HttpResponse.error();
      },
      () => Response.json({ data: aCardPayment() }, { status: 200 }),
    );
    const info = vi.spyOn(notify, "info");
    const { dialog, queryClient } = await openDialog();
    await pick(dialog, /^Cartão Exemplo/);
    await installments(dialog, "3");
    await give(dialog);
    await within(dialog).findByText(/Não recebemos a resposta do servidor/);
    await act(() => queryClient.invalidateQueries());
    expect(picker(dialog)).toHaveTextContent("Cartão Exemplo · Fazenda Modelo");
    await give(dialog);

    await waitFor(() => expect(info).toHaveBeenCalledWith("Este registro já tinha sido salvo. Nada foi duplicado."));
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual(sent[0]);
  });

  it("asks for another choice with 'Registrar outro' when the offer ended", async () => {
    const reused = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";
    const sent = capture(
      () => {
        serveOffered([]);
        return HttpResponse.error();
      },
      () => Response.json(errorBody("idempotency_key_reused", reused), { status: 422 }),
    );
    const { dialog, queryClient } = await openDialog();
    await pick(dialog, /^Cartão Exemplo/);
    await give(dialog);
    await within(dialog).findByText(/Não recebemos a resposta do servidor/);
    await act(() => queryClient.invalidateQueries());
    await give(dialog);
    await within(dialog).findByText(reused);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar outro" }));

    await waitFor(() => expect(picker(dialog)).toHaveAccessibleDescription(/Escolha a conta/));
    expect(sent).toHaveLength(2);
  });

  it("shows the card's refusal in the dialog and keeps what was typed", async () => {
    const message = "Este cartão não pode ser usado agora. Fale com um dono da Fazenda Modelo.";
    capture(() => failure(422, "card_unavailable_in_other_company", message));
    const { dialog } = await openDialog();
    await pick(dialog, /^Cartão Exemplo/);
    await installments(dialog, "3");
    await give(dialog);
    const text = await within(dialog).findByText(message);
    expect(text.closest("[role='alert']")).not.toBeNull();
    expect(within(dialog).getByRole("textbox", { name: "Parcelas no cartão" })).toHaveValue("3");
  });

  it("is not offered while credit cards are off", async () => {
    offered.value = false;
    serveOffered([CREDIT_OFFER, { ...CREDIT_OFFER, account_id: "other", account_name: "Caixa Modelo", credit_card: false }]);
    const { dialog } = await openDialog();
    await userEvent.click(picker(dialog));
    expect(await screen.findByRole("option", { name: /^Caixa Modelo/ })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /^Cartão Exemplo/ })).not.toBeInTheDocument();
  });
});

function serveReversal(answer: () => Response = () => new Response(null, { status: 204 })) {
  const calls: { id: string; company: string | null }[] = [];
  server.use(
    http.delete("/intercompany-payments/{id}", ({ params, request, response }) => {
      calls.push({ id: String(params.id), company: request.headers.get("X-Company-Id") });
      return response.untyped(answer());
    }),
    http.get("/intercompany-payments/{id}", ({ response }) => response(200).json({ data: aCardPayment() })),
  );
  return calls;
}

describe("undoing the payment in the company that paid", () => {
  const dialog = () => (
    <ReverseSettlementDialog
      settlement={SETTLEMENT}
      open
      onOpenChange={() => undefined}
      undone={false}
      onReversed={() => undefined}
      onRefresh={() => undefined}
    />
  );

  it("says that the purchase leaves the card", async () => {
    serveReversal();
    renderPage(dialog());
    expect(
      await screen.findByText(
        "A compra sai do cartão Cartão Exemplo da Fazenda Modelo e a baixa é desfeita. O acerto entre as companhias é removido. A parcela 1 volta a ficar em aberto.",
      ),
    ).toBeInTheDocument();
  });

  it("waits for the payment before it can be confirmed, and reads it again after a failure", async () => {
    const calls = serveReversal();
    let fail = () => {};
    const held = new Promise<void>((resolve) => (fail = resolve));
    let reads = 0;
    server.use(
      http.get("/intercompany-payments/{id}", async ({ response }) => {
        reads += 1;
        if (reads > 1) return response(200).json({ data: aCardPayment() });
        await held;
        return response.untyped(failure(500, "internal", "Erro interno."));
      }),
    );
    renderPage(dialog());
    expect(await screen.findByText("Carregando o pagamento…")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Estornar baixa" })).toBeDisabled();
    fail();
    expect(await screen.findByText("Não foi possível carregar o pagamento.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Estornar baixa" })).toBeDisabled();
    expect(screen.queryByText(/lançamento sai da conta/)).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText(/^A compra sai do cartão/)).toBeInTheDocument();
    expect(screen.getByRole("alertdialog")).toContainElement(document.activeElement as HTMLElement);
    await giveReason();
    await userEvent.click(screen.getByRole("button", { name: "Estornar baixa" }));
    await waitFor(() => expect(calls).toHaveLength(1));
  });

  it("closes, tells and reads the conta again when the payment no longer exists", async () => {
    let titles = 0;
    serveTitle(() => {
      titles += 1;
      return aTitle({ status: "settled", has_settlements: true, settlements: [SETTLEMENT] });
    });
    server.use(
      http.get("/intercompany-payments/{id}", ({ response }) =>
        response.untyped(failure(404, "not_found", "Registro não encontrado.")),
      ),
    );
    const info = vi.spyOn(notify, "info");
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click((await screen.findAllByRole("button", { name: /^Estornar a baixa/ }))[0]);
    await waitFor(() => expect(info).toHaveBeenCalledWith("Essa baixa não existe mais."));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(titles).toBeGreaterThan(1));
    expect(info).toHaveBeenCalledTimes(1);
  });

  it("only closes when the purchase has a refund, and shows the card's refusal", async () => {
    const message = "Este pagamento não pode ser estornado agora. Fale com um dono da Fazenda Modelo.";
    const refund = "Esta compra tem um reembolso. Estorne o reembolso antes.";
    let answer = failure(422, "card_unavailable_in_other_company", message);
    serveReversal(() => answer);
    renderPage(dialog());
    await screen.findByText(/^A compra sai do cartão/);
    await giveReason();
    await userEvent.click(screen.getByRole("button", { name: "Estornar baixa" }));
    expect(await screen.findByText(message)).toBeInTheDocument();
    answer = failure(422, "card_purchase_has_refund", refund);
    await giveReason();
    await userEvent.click(screen.getByRole("button", { name: "Estornar baixa" }));
    expect(await screen.findByText(refund)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar baixa" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Fechar" })).toBeInTheDocument();
  });
});

function serveBill(line: Partial<components["schemas"]["CardBillLineData"]> = {}) {
  serveCards([aCreditCard()]);
  const data = aCardBillLine({
    description: "Peças do secador",
    installments: 3,
    settlement_id: null,
    intercompany: { payment_id: PAYMENT_ID, company_name: PAYER, refund_id: null },
    ...line,
  });
  server.use(
    http.get("/card-bills/{id}", ({ response }) =>
      response(200).json({
        data: { bill: aCardBill(), lines: [data], lines_restricted: false, payments: [], carries: [] },
      }),
    ),
  );
}

const LINE = `Pagamento da ${PAYER}: Peças do secador`;

async function lineMenu(line = LINE) {
  await userEvent.click((await screen.findAllByRole("button", { name: `Ações de ${line}` }))[0]);
  return (await screen.findAllByRole("menuitem")).map((item) => item.textContent);
}

describe("the purchase on the card's bill", () => {
  it("names the company that paid, links the conta a receber and is undone by the owner, in the page's company", async () => {
    act(() => setActiveCompanyId("company-1"));
    serveBill();
    const calls = serveReversal();
    const success = vi.spyOn(notify, "success");
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    expect((await screen.findAllByText(LINE))[0]).toBeInTheDocument();
    expect(screen.getAllByText("1 de 3")[0]).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Ver a conta a receber" })[0]).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber?origem=intercompany_receivable&origem_id=${PAYMENT_ID}`,
    );
    const items = await lineMenu();
    expect(items).toContain("Mover para a próxima fatura");
    expect(items).toContain("Estornar pagamento");
    expect(items).not.toContain("Lançar reembolso");
    expect(items).not.toContain("Estornar");
    await userEvent.click(screen.getByRole("menuitem", { name: "Estornar pagamento" }));
    const dialog = await screen.findByRole("alertdialog", { name: `Estornar o pagamento da ${PAYER}?` });
    expect(
      within(dialog).getByText(
        `A compra sai das faturas de Cartão Exemplo e continua nelas como estornada, fora do total. A conta a receber é removida. Na ${PAYER}, a baixa é desfeita e a conta volta a ficar em aberto.`,
      ),
    ).toBeInTheDocument();
    act(() => setActiveCompanyId("company-2"));
    await giveReason();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar pagamento" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Pagamento estornado."));
    expect(calls).toEqual([{ id: PAYMENT_ID, company: "company-1" }]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "O que está na fatura" })).toHaveFocus());
  });

  it("only moves for a member who is not an owner", async () => {
    serveBill();
    renderPage(<CardBillPage id={CARD_BILL_ID} />, {
      membership: restrictedTo("title:read", "account:read", "settlement:update", "transaction:create", "transaction:delete"),
    });
    expect(await lineMenu()).toEqual(["Mover para a próxima fatura", "Mover para a fatura anterior"]);
  });
});

it("says in the extrato that undoing takes the purchase out of the bills", async () => {
  serveAccounts([anAccount(), aCard({ id: CARD_ID, has_bills: true })]);
  serveCards([aCreditCard()]);
  serveTransactions(() => [
    aTransaction({
      account_id: CARD_ID,
      account_name: "Cartão Exemplo",
      origin: "intercompany",
      intercompany: { payment_id: PAYMENT_ID, company_name: PAYER, refund_id: null },
    }),
  ]);
  renderPage(<TransactionsPage />);
  await userEvent.click((await screen.findAllByRole("button", { name: /^Ações d/ }))[0]);
  await userEvent.click(await screen.findByRole("menuitem", { name: "Estornar pagamento" }));
  expect(await screen.findByText(/^A compra sai das faturas de Cartão Exemplo e continua nelas/)).toBeInTheDocument();
});

describe("offering the company's credit card", () => {
  it("marks it as a credit card, and hides it while they are off", async () => {
    serveAccounts([anAccount(), aCard({ id: CARD_ID, name: "Cartão Exemplo", has_bills: true })]);
    serveLinks([aLink({ id: LINK_ID })]);
    const view = renderPage(<SharedAccountsPage />);
    expect(await screen.findByRole("switch", { name: /^Oferecer Cartão Exemplo/ })).toBeInTheDocument();
    expect(screen.getByText("Cartão de crédito")).toBeInTheDocument();
    view.unmount();
    offered.value = false;
    renderPage(<SharedAccountsPage />);
    expect(await screen.findByRole("switch", { name: /^Oferecer Sicredi Principal/ })).toBeInTheDocument();
    expect(screen.queryByRole("switch", { name: /^Oferecer Cartão Exemplo/ })).not.toBeInTheDocument();
  });
});
