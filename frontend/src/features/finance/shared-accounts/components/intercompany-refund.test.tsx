import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { canOfferNotCharged } from "../../api/not-charged";
import { CardBillPage } from "../../components/card-bill-page";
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
  anInstallment,
} from "../../test/factories";
import { renderPage, serveAccounts, serveCards, serveTitle, serveTransactions } from "../../test/helpers";
import { PAYMENT_ID, aCardPayment, failure, serveOffered } from "../test/serve";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const offered = vi.hoisted(() => ({ value: true }));
vi.mock("../../lib/credit-cards", () => ({
  get CREDIT_CARDS_OFFERED() {
    return offered.value;
  },
}));

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

type Schemas = components["schemas"];
type Refund = Schemas["IntercompanyRefundData"];
type Sent = { key: string | null; company: string | null; body: unknown };

const PAYER = "Cerealista Exemplo";
const OWNER_OF_CARD = "Fazenda Modelo";
const REFUND_ID = "1c000000-0000-4000-8000-0000000000f1";

const aRefund = (overrides: Partial<Refund> = {}): Refund => ({
  id: REFUND_ID,
  payment_id: PAYMENT_ID,
  amount: 10_000,
  reduced_amount: 3_000,
  owed_amount: 7_000,
  refunded_on: "2026-11-10",
  created_at: "2026-11-10T12:00:00Z",
  ...overrides,
});

let payment: Schemas["IntercompanyPaymentData"];

const paidTitle = () =>
  aTitle({
    description: "Peças do secador",
    status: "settled",
    settled_amount: 120_000,
    open_amount: 0,
    has_settlements: true,
    installments: [anInstallment({ amount: 120_000, settled: 120_000, open: 0, status: "settled" })],
    settlements: [
      aSettlement({
        account_id: null,
        account_name: null,
        kind: "intercompany",
        amount: 120_000,
        net: 120_000,
        settled_on: "2026-10-20",
        intercompany: { payment_id: PAYMENT_ID, account_name: "Cartão Exemplo", company_name: OWNER_OF_CARD },
      }),
    ],
  });

function capture(...answers: (() => Response)[]) {
  const sent: Sent[] = [];
  server.use(
    http.post("/intercompany-payments/{id}/refunds", async ({ request, response }) => {
      sent.push({
        key: request.headers.get("Idempotency-Key"),
        company: request.headers.get("X-Company-Id"),
        body: await request.json(),
      });
      const answer = answers[sent.length - 1];
      return response.untyped(answer ? answer() : Response.json({ data: aRefund() }, { status: 201 }));
    }),
  );
  return sent;
}

function captureReversal(answer: () => Response = () => new Response(null, { status: 204 })) {
  const calls: { id: string; company: string | null }[] = [];
  server.use(
    http.delete("/intercompany-refunds/{id}", ({ params, request, response }) => {
      calls.push({ id: String(params.id), company: request.headers.get("X-Company-Id") });
      return response.untyped(answer());
    }),
  );
  return calls;
}

beforeEach(() => {
  resetNavigation();
  sessionStorage.clear();
  localStorage.clear();
  offered.value = true;
  payment = aCardPayment();
  serveAccounts([anAccount(), aCard({ id: CARD_ID, has_bills: true })]);
  serveCards([aCreditCard()]);
  serveOffered([]);
  serveTitle(paidTitle);
  server.use(http.get("/intercompany-payments/{id}", ({ response }) => response(200).json({ data: payment })));
});

const REGISTER = "Registrar reembolso";
const press = (dialog: HTMLElement, name: string) => userEvent.click(within(dialog).getByRole("button", { name }));

async function openMenu(name: RegExp) {
  await userEvent.click((await screen.findAllByRole("button", { name }))[0]);
}

async function openRefund() {
  const view = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
  await openMenu(/^Ações da baixa de 20\/10\/2026/);
  await userEvent.click(await screen.findByRole("menuitem", { name: REGISTER }));
  const dialog = await screen.findByRole("dialog", { name: REGISTER });
  const amount = await within(dialog).findByRole("textbox", { name: "Valor do reembolso" });
  return { ...view, dialog, amount };
}

async function fill(dialog: HTMLElement, amount: string, date: string) {
  const value = within(dialog).getByRole("textbox", { name: "Valor do reembolso" });
  await userEvent.clear(value);
  await userEvent.type(value, amount);
  const day = within(dialog).getByRole("textbox", { name: "Data do reembolso" });
  await userEvent.clear(day);
  await userEvent.type(day, date);
}

describe("recording a refund in the company that paid", () => {
  it("says the limit and the effect, sends it with a key in the page's company, and tells what is left to receive", async () => {
    act(() => setActiveCompanyId("company-1"));
    payment = aCardPayment({ refunds: [aRefund({ amount: 20_000 })] });
    const sent = capture();
    const success = vi.spyOn(notify, "success");
    const { dialog, amount } = await openRefund();
    expect(within(dialog).getByText("Compra «Peças do secador», paga com Cartão Exemplo")).toBeInTheDocument();
    expect(amount).toHaveFocus();
    expect(amount).toHaveAccessibleDescription(
      /Pode reembolsar até R\$\s1\.000,00\..*O que passar disso, a Fazenda Modelo fica devendo a esta companhia\./,
    );
    await fill(dialog, "10000", "10/11/2026");
    act(() => setActiveCompanyId("company-2"));
    await press(dialog, REGISTER);

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        expect.stringMatching(/^Reembolso registrado\. A Fazenda Modelo passa a dever R\$\s70,00 a esta companhia\.$/),
      ),
    );
    expect(sent).toEqual([
      { key: expect.any(String), company: "company-1", body: { amount: 10_000, refunded_on: "2026-11-10" } },
    ]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Baixas" })).toHaveFocus());
  });

  it("refuses more than what is left and a date before the payment", async () => {
    const sent = capture();
    const { dialog, amount } = await openRefund();
    await fill(dialog, "120001", "19/10/2026");
    await press(dialog, REGISTER);
    await waitFor(() =>
      expect(amount).toHaveAccessibleDescription(/O reembolso passa do que ainda pode ser reembolsado\./),
    );
    expect(within(dialog).getByText("A data não pode ser anterior ao pagamento.")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("sends the first body again after a lost answer, also when the refund was saved and nothing is left", async () => {
    const sent = capture(
      () => {
        payment = aCardPayment({ refunds: [aRefund({ amount: 120_000 })] });
        return HttpResponse.error();
      },
      () => Response.json({ data: aRefund({ amount: 120_000, owed_amount: 0 }) }, { status: 200 }),
    );
    const info = vi.spyOn(notify, "info");
    const { dialog, queryClient } = await openRefund();
    await fill(dialog, "120000", "10/11/2026");
    await press(dialog, REGISTER);
    await within(dialog).findByText(/Não recebemos a resposta do servidor/);
    await act(() => queryClient.invalidateQueries());
    await press(dialog, REGISTER);

    await waitFor(() => expect(info).toHaveBeenCalledWith("Este registro já tinha sido salvo. Nada foi duplicado."));
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual(sent[0]);
  });

  it("shows what is left before 'Registrar outro' when a changed amount follows a lost answer", async () => {
    const reused = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";
    const sent = capture(
      () => {
        payment = aCardPayment({ refunds: [aRefund({ amount: 100_000 })] });
        return HttpResponse.error();
      },
      () => failure(422, "idempotency_key_reused", reused),
    );
    const { dialog, amount } = await openRefund();
    await fill(dialog, "100000", "10/11/2026");
    await press(dialog, REGISTER);
    await within(dialog).findByText(/Não recebemos a resposta do servidor/);
    expect(amount).toHaveAccessibleDescription(/Pode reembolsar até R\$\s1\.200,00\./);
    await fill(dialog, "15000", "10/11/2026");
    await press(dialog, REGISTER);
    expect(await within(dialog).findByRole("button", { name: "Registrar outro" })).toBeInTheDocument();
    await waitFor(() => expect(amount).toHaveAccessibleDescription(/Pode reembolsar até R\$\s200,00\./));
    expect(sent).toHaveLength(2);
  });

  it("reads the limit again when the server refuses the amount", async () => {
    const message = "O reembolso passa do valor da compra.";
    capture(() => {
      payment = aCardPayment({ refunds: [aRefund({ amount: 100_000 })] });
      return failure(422, "card_refund_over_purchase", message);
    });
    const { dialog, amount } = await openRefund();
    await fill(dialog, "50000", "10/11/2026");
    await press(dialog, REGISTER);
    await waitFor(() => expect(amount).toHaveAccessibleDescription(/Pode reembolsar até R\$\s200,00\./));
    expect(amount).toHaveAccessibleDescription(new RegExp(message));
    expect(amount).toHaveValue("500,00");
  });

  it.each([
    ["account_not_offered", "Esta conta não está disponível para esta companhia.", / Um dono da Fazenda Modelo ainda pode fazer isto pela Fazenda Modelo\.$/],
    ["card_unavailable_in_other_company", "Este reembolso não pode ser lançado agora. Fale com um dono da Fazenda Modelo.", /agora\. Fale com um dono da Fazenda Modelo\.$/],
  ])("shows %s in the dialog", async (code, message, expected) => {
    capture(() => failure(422, code, message));
    const { dialog } = await openRefund();
    await fill(dialog, "10000", "10/11/2026");
    await press(dialog, REGISTER);
    const text = await within(dialog).findByText((content) => content.startsWith(message));
    expect(text).toHaveTextContent(expected);
    expect(text.closest("[role='alert']")).not.toBeNull();
  });

  it("closes and tells when the payment was undone", async () => {
    capture(() => failure(404, "not_found", "Registro não encontrado."));
    const info = vi.spyOn(notify, "info");
    const { dialog } = await openRefund();
    await fill(dialog, "10000", "10/11/2026");
    await press(dialog, REGISTER);
    await waitFor(() => expect(info).toHaveBeenCalledWith("Isso já foi estornado."));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("puts the menu beside the date of the baixa on a phone", async () => {
    setViewportWidth(360);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const menu = await screen.findByRole("button", { name: /^Ações da baixa de 20\/10\/2026/ });
    expect(menu.parentElement).toContainElement(screen.getByRole("heading", { name: "20/10/2026 · Parcela 1" }));
  });

  it("explains when everything was refunded", async () => {
    payment = aCardPayment({ refunds: [aRefund({ amount: 120_000 })] });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await openMenu(/^Ações da baixa de 20\/10\/2026/);
    const item = await screen.findByRole("menuitem", { name: new RegExp(`^${REGISTER}`) });
    expect(item).toHaveAttribute("aria-disabled", "true");
    expect(item).toHaveAccessibleDescription("Esta compra já foi toda reembolsada.");
  });

  it.each([
    ["the payment was not made with a credit card", () => (payment = aCardPayment({ credit_card: false })), undefined],
    ["credit cards are off", () => (offered.value = false), undefined],
    [
      "the member can't use another company's account",
      () => undefined,
      restrictedTo("title:read", "settlement:read", "settlement:create", "settlement:delete"),
    ],
  ])("is not offered when %s", async (_case, arrange, membership) => {
    arrange();
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership });
    await screen.findAllByText("Paga com a conta Cartão Exemplo da Fazenda Modelo");
    await waitFor(() => expect(screen.queryByRole("button", { name: /^Ações da baixa/ })).not.toBeInTheDocument());
  });
});

describe("the refunds of the paid conta", () => {
  it("lists what each one did and undoes it, in the page's company", async () => {
    act(() => setActiveCompanyId("company-1"));
    payment = aCardPayment({ refunds: [aRefund()] });
    const calls = captureReversal();
    const success = vi.spyOn(notify, "success");
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const list = await screen.findByRole("list", { name: "Reembolsos" });
    expect(list).toHaveTextContent(
      /10\/11\/2026 · R\$\s100,00 · R\$\s30,00 abatidos da dívida · R\$\s70,00 a receber da Fazenda Modelo/,
    );
    expect(within(list).getByRole("link", { name: "Ver a conta a receber" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber?origem=intercompany_refund_receivable&origem_id=${REFUND_ID}`,
    );
    await userEvent.click(within(list).getByRole("button", { name: "Estornar o reembolso de 10/11/2026" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar o reembolso de 10/11/2026?" });
    expect(dialog).toHaveTextContent(
      /R\$\s100,00 voltam a contar como despesa e o que ele abateu volta a ser devido\. O que ele criou a receber da Fazenda Modelo é removido\./,
    );
    act(() => setActiveCompanyId("company-2"));
    await press(dialog, "Estornar reembolso");
    await waitFor(() => expect(success).toHaveBeenCalledWith("Reembolso estornado."));
    expect(calls).toEqual([{ id: REFUND_ID, company: "company-1" }]);
  });

  it("leaves out what is zero", async () => {
    payment = aCardPayment({ refunds: [aRefund({ reduced_amount: 10_000, owed_amount: 0 })] });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const list = await screen.findByRole("list", { name: "Reembolsos" });
    expect(list).not.toHaveTextContent("a receber");
    await userEvent.click(within(list).getByRole("button", { name: /^Estornar o reembolso/ }));
    const dialog = await screen.findByRole("alertdialog");
    await waitFor(() => expect(dialog).not.toHaveTextContent("O que ele criou"));
  });

  it("reads them again after an error", async () => {
    let fail = true;
    payment = aCardPayment({ refunds: [aRefund()] });
    server.use(
      http.get("/intercompany-payments/{id}", ({ response }) =>
        fail ? response.untyped(failure(500, "internal", "Erro.")) : response(200).json({ data: payment }),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByText("Não foi possível carregar os reembolsos.");
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("list", { name: "Reembolsos" })).toBeInTheDocument();
  });
});

describe("the contas a refund touches", () => {
  it("shows the part a refund settled, with nothing to undo in the baixa", async () => {
    serveTitle(() =>
      aTitle({
        origin: "intercompany_payable",
        origin_id: PAYMENT_ID,
        settlements: [
          aSettlement({ kind: "offset", account_id: null, account_name: null, offset_purpose: "intercompany_refund" }),
        ],
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText("Abatida por um reembolso")).toBeInTheDocument();
    expect(screen.getByText("Para desfazer, estorne o reembolso.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^(Estornar|Editar) a baixa/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/^Comprovante/)).not.toBeInTheDocument();
  });

  it.each([
    ["receivable", "intercompany_refund_receivable", "expense", OWNER_OF_CARD],
    ["payable", "intercompany_refund_payable", "account", PAYER],
  ] as const)("opens the origin of a %s by the payment", async (kind, origin, side, company) => {
    const asked: string[] = [];
    payment = aCardPayment({ side, other_company_name: company, refunds: [aRefund()] });
    server.use(
      http.get("/intercompany-payments/{id}", ({ params, response }) => {
        asked.push(String(params.id));
        return response(200).json({ data: payment });
      }),
    );
    serveTitle(() =>
      Object.assign(aTitle({ kind, origin, origin_id: REFUND_ID }), {
        counterpart_company_name: company,
        intercompany_payment_id: PAYMENT_ID,
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind={kind} />);
    expect(await screen.findByText("Reembolso de 10/11/2026")).toBeInTheDocument();
    expect(screen.queryByText(/Peças do secador/)).not.toBeInTheDocument();
    expect(screen.getByText("Reembolso entre companhias")).toBeInTheDocument();
    expect(new Set(asked)).toEqual(new Set([PAYMENT_ID]));
  });

  it("reads the origin in the page's company", async () => {
    act(() => setActiveCompanyId("company-1"));
    const companies: (string | null)[] = [];
    payment = aCardPayment({ refunds: [aRefund()] });
    server.use(
      http.get("/intercompany-payments/{id}", ({ request, response }) => {
        companies.push(request.headers.get("X-Company-Id"));
        return response(200).json({ data: payment });
      }),
    );
    serveTitle(() => {
      act(() => setActiveCompanyId("company-2"));
      return aTitle({
        kind: "receivable",
        origin: "intercompany_refund_receivable",
        origin_id: REFUND_ID,
        intercompany_payment_id: PAYMENT_ID,
      });
    });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    expect(await screen.findByText("Reembolso de 10/11/2026")).toBeInTheDocument();
    expect(new Set(companies)).toEqual(new Set(["company-1"]));
  });

  it("never offers 'Não cobrado' on them", () => {
    for (const origin of ["intercompany_refund_payable", "intercompany_refund_receivable"]) {
      expect(canOfferNotCharged(aTitle({ origin }), true)).toBe(false);
    }
  });
});

function serveBill(line: Partial<Schemas["CardBillLineData"]>) {
  const data = aCardBillLine({ settlement_id: null, ...line });
  server.use(
    http.get("/card-bills/{id}", ({ response }) =>
      response(200).json({
        data: { bill: aCardBill(), lines: [data], lines_restricted: false, payments: [], carries: [] },
      }),
    ),
  );
}

describe("the card's company", () => {
  beforeEach(() => {
    payment = aCardPayment({ side: "account", other_company_name: PAYER, refunds: [aRefund()] });
  });

  it("records a refund from the line of the purchase", async () => {
    serveBill({
      description: "Peças do secador",
      intercompany: { payment_id: PAYMENT_ID, company_name: PAYER, refund_id: null },
    });
    const sent = capture();
    const success = vi.spyOn(notify, "success");
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    await openMenu(/^Ações de Pagamento da/);
    await userEvent.click(await screen.findByRole("menuitem", { name: REGISTER }));
    const dialog = await screen.findByRole("dialog", { name: REGISTER });
    expect(within(dialog).getByText(`Compra «Peças do secador», para a ${PAYER}`)).toBeInTheDocument();
    await within(dialog).findByRole("textbox", { name: "Valor do reembolso" });
    await fill(dialog, "10000", "10/11/2026");
    await press(dialog, REGISTER);
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        expect.stringMatching(new RegExp(`^Reembolso registrado\\. Esta companhia passa a dever R\\$\\s70,00 à ${PAYER}\\.$`)),
      ),
    );
    expect(sent[0].body).toEqual({ amount: 10_000, refunded_on: "2026-11-10" });
  });

  const REFUND_LINE = {
    kind: "credit",
    description: `Reembolso da ${PAYER}: Peças do secador`,
    amount: -10_000,
    occurred_on: "2026-11-10",
  };

  it("undoes the refund of the line, named as it comes", async () => {
    serveBill({ ...REFUND_LINE, intercompany: { payment_id: PAYMENT_ID, company_name: PAYER, refund_id: REFUND_ID } });
    const calls = captureReversal();
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    expect((await screen.findAllByText(REFUND_LINE.description))[0]).toBeInTheDocument();
    await openMenu(/^Ações de Reembolso da/);
    expect(screen.queryByRole("menuitem", { name: "Estornar pagamento" })).not.toBeInTheDocument();
    await userEvent.click(await screen.findByRole("menuitem", { name: "Estornar reembolso" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar o reembolso de 10/11/2026?" });
    expect(dialog).toHaveTextContent(`A conta a pagar à ${PAYER} que ele criou é removida.`);
    await press(dialog, "Estornar reembolso");
    await waitFor(() => expect(calls.map((call) => call.id)).toEqual([REFUND_ID]));
  });

  it("offers nothing on a refund already undone", async () => {
    serveBill({
      ...REFUND_LINE,
      reversed: true,
      intercompany: { payment_id: PAYMENT_ID, company_name: PAYER, refund_id: null },
    });
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    await screen.findAllByText(REFUND_LINE.description);
    expect(screen.queryByRole("button", { name: /^Ações de Reembolso/ })).not.toBeInTheDocument();
  });

  it("names and undoes the refund in the extrato", async () => {
    serveTransactions(() => [
      aTransaction({
        account_id: CARD_ID,
        direction: "in",
        amount: 10_000,
        occurred_on: "2026-11-10",
        origin: "intercompany",
        description: REFUND_LINE.description,
        intercompany: { payment_id: PAYMENT_ID, company_name: PAYER, refund_id: REFUND_ID },
      }),
    ]);
    const calls = captureReversal();
    renderPage(<TransactionsPage />);
    expect((await screen.findAllByText(REFUND_LINE.description))[0]).toBeInTheDocument();
    expect(screen.getAllByText(`Reembolso de uma compra da ${PAYER}`)[0]).toBeInTheDocument();
    await openMenu(/^Ações d/);
    expect(await screen.findByText(`Vem de um reembolso da ${PAYER}: use Estornar reembolso.`)).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Estornar pagamento" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("menuitem", { name: "Estornar reembolso" }));
    await press(await screen.findByRole("alertdialog"), "Estornar reembolso");
    await waitFor(() => expect(calls.map((call) => call.id)).toEqual([REFUND_ID]));
  });
});
