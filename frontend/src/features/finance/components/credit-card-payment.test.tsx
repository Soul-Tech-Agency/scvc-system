import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import {
  CARD_BILL_ID,
  CARD_ID,
  CREDIT_CARD_ID,
  aCard,
  aCreditCard,
  aDebitCard,
  aSettlement,
  aTitle,
  anAccount,
} from "../test/factories";
import { reopensBillText } from "../lib/card-texts";
import { giveReason, renderPage, serveAccounts, serveCards, serveTitle } from "../test/helpers";
import { SettlementDialog } from "./settlement-dialog";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const offered = vi.hoisted(() => ({ value: true }));
vi.mock("../lib/credit-cards", () => ({
  get CREDIT_CARDS_OFFERED() {
    return offered.value;
  },
}));

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const mark = { id: CREDIT_CARD_ID, name: "Cartão Exemplo", kind: "credit" };

type Preview = { refused?: boolean; paid?: number; open?: number; reopened?: { due_on: string; open_amount: number }[] };

function servePreview({ refused = false, paid, open = 12_345, reopened = [] }: Preview = {}) {
  const asked: { query: Record<string, string>; company: string | null }[] = [];
  server.use(
    http.get("/cards/{id}/purchase-bills", ({ request, response }) => {
      const query = Object.fromEntries(new URL(request.url).searchParams);
      asked.push({ query, company: request.headers.get("X-Company-Id") });
      const count = Number(query.installments);
      const bills = Array.from({ length: count }, (_, index) => ({
        installment: index + 1,
        month: `2026-0${index + 1}`,
        closes_on: `2026-0${index + 1}-25`,
        due_on: `2026-0${index + 2}-05`,
        amount: Number(query.amount) / count,
        paid: paid === index + 1,
        open_amount: open,
        closed: refused,
      }));
      return response(200).json({ data: { bills, refused, reopened } });
    }),
  );
  return asked;
}

function captureSettlements(refusal?: { code: string; message: string; field?: string }) {
  const bodies: Record<string, unknown>[] = [];
  server.use(
    http.post("/settlements", async ({ request, response }) => {
      bodies.push((await request.json()) as Record<string, unknown>);
      if (refusal) return response(422).json(errorBody(refusal.code, refusal.message, refusal.field));
      return response(201).json({ data: aSettlement({ card: mark }) });
    }),
  );
  return bodies;
}

async function openWithCard(kind: "payable" | "receivable" = "payable") {
  renderPage(<SettlementDialog open onOpenChange={() => undefined} title={aTitle({ kind })} />);
  const dialog = await screen.findByRole("dialog");
  await userEvent.click(within(dialog).getByRole("combobox", { name: kind === "payable" ? "Pagar com" : "Receber na conta" }));
  return dialog;
}

async function chooseCard(dialog: HTMLElement, installments: string) {
  await userEvent.click(await screen.findByRole("option", { name: /Cartão Exemplo/ }));
  const field = within(dialog).getByRole("textbox", { name: "Parcelas no cartão" });
  await userEvent.clear(field);
  if (installments) await userEvent.type(field, installments);
  return field;
}

const submit = (dialog: HTMLElement) =>
  userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

beforeEach(() => {
  offered.value = true;
  serveAccounts([anAccount(), aCard({ id: CARD_ID, name: "Conta do cartão", has_bills: true })]);
  serveCards([aCreditCard({}, { available: null }), aDebitCard()]);
});

describe("paying an account with a credit card", () => {
  it("shows the bills of the installments and sends the card's own account, in the page's company", async () => {
    act(() => setActiveCompanyId("company-1"));
    const asked = servePreview();
    const bodies = captureSettlements();
    const dialog = await openWithCard();
    expect(await screen.findByRole("option", { name: /Cartão Exemplo/ })).toHaveTextContent(/total devido R\$\s1\.500,00/);
    expect(screen.queryByRole("option", { name: /Conta do cartão/ })).not.toBeInTheDocument();
    await chooseCard(dialog, "2");
    const total = aTitle().installments[0].open;
    const bills = await within(dialog).findByRole("list", { name: "Faturas da compra" });
    expect(within(bills).getAllByRole("listitem")).toHaveLength(2);
    expect(within(bills).getByText(/^1 de 2 · fatura que vence em 05\/02\/2026 · R\$/)).toBeInTheDocument();
    expect(asked.at(-1)).toMatchObject({ query: { amount: String(total), installments: "2" }, company: "company-1" });
    expect(within(dialog).getAllByText(/^Compra com Cartão Exemplo: R\$/)[0]).toBeInTheDocument();
    await submit(dialog);
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ account_id: CARD_ID, card_id: CREDIT_CARD_ID, installments: 2, amount: total });
  });

  it.each(["", "0", "100"])("refuses %j installments", async (installments) => {
    servePreview();
    const bodies = captureSettlements();
    const dialog = await openWithCard();
    const field = await chooseCard(dialog, installments);
    await submit(dialog);
    await waitFor(() => expect(field).toHaveAccessibleDescription("Informe de 1 a 99 parcelas."));
    expect(bodies).toEqual([]);
  });

  it("warns about a paid bill and the limit, and still pays", async () => {
    serveCards([aCreditCard({}, { available: 100 })]);
    servePreview({ paid: 1 });
    const bodies = captureSettlements();
    const dialog = await openWithCard();
    await chooseCard(dialog, "1");
    expect(await within(dialog).findByText("Entra na fatura que vence em 05/02/2026.")).toBeInTheDocument();
    expect(within(dialog).getByText(/^Esta fatura já foi paga\. A compra vai deixar R\$\s123,45 em aberto nela\.$/)).toBeInTheDocument();
    expect(within(dialog).getByText("Esta compra passa do limite do cartão.")).toBeInTheDocument();
    await submit(dialog);
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ installments: 1 });
  });

  it("doesn't warn about a paid bill whose credit covers the purchase", async () => {
    servePreview({ paid: 1, open: 0 });
    const dialog = await openWithCard();
    await chooseCard(dialog, "1");
    expect(await within(dialog).findByText(/^Entra na fatura que vence em/)).toBeInTheDocument();
    expect(within(dialog).queryByText(/já foi paga/)).not.toBeInTheDocument();
  });

  it("says which later bills owe again, before saving", async () => {
    servePreview({ reopened: [{ due_on: "2026-04-05", open_amount: 10_000 }] });
    const dialog = await openWithCard();
    await chooseCard(dialog, "1");
    expect(
      await within(dialog).findByText(/^A fatura que vence em 05\/04\/2026 volta a ter R\$\s100,00 em aberto\.$/),
    ).toBeInTheDocument();
  });

  it("warns without an amount when the member can't see what the bill has open", () => {
    expect(reopensBillText(null)).toBe("Esta fatura já foi paga, e a compra entra nela.");
  });

  it("says when a bill is closed and shows the refusal of the date", async () => {
    servePreview({ refused: true });
    const message = "Este cartão tem faturas a partir de 01/01/2026.";
    captureSettlements({ code: "card_before_start", message });
    const dialog = await openWithCard();
    await chooseCard(dialog, "1");
    const date = within(dialog).getByRole<HTMLInputElement>("textbox", { name: "Data da baixa" });
    expect(
      await within(dialog).findByText(`O mês ${date.value.slice(3)} está fechado. Um dono precisa reabrir o mês.`),
    ).toBeInTheDocument();
    await submit(dialog);
    await waitFor(() =>
      expect(within(dialog).getByRole("textbox", { name: "Data da baixa" })).toHaveAccessibleDescription(
        expect.stringContaining(message),
      ),
    );
  });

  it("offers only debit cards to pay while credit cards are not offered", async () => {
    offered.value = false;
    await openWithCard();
    expect(await screen.findByRole("option", { name: /Cartão da oficina/ })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /Cartão Exemplo/ })).not.toBeInTheDocument();
  });

  it("offers only debit cards to receive while credit cards are not offered", async () => {
    offered.value = false;
    await openWithCard("receivable");
    expect(await screen.findByRole("option", { name: /Cartão da oficina/ })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /Cartão Exemplo/ })).not.toBeInTheDocument();
  });
});

describe("an account paid with a credit card", () => {
  const purchase = aSettlement({
    amount: 60_000,
    net: 60_000,
    card: mark,
    account_id: CARD_ID,
    account_name: "Cartão Exemplo",
    bills: [
      { bill_id: CARD_BILL_ID, installment: 1, due_on: "2026-02-05", amount: 30_000 },
      { bill_id: CARD_ID, installment: 2, due_on: "2026-03-05", amount: 30_000 },
    ],
  });

  it("names the card and links to the bills, without editing", async () => {
    serveTitle(() => ({ ...aTitle({ amount: 100_000, has_settlements: true }), settlements: [purchase] }) as never);
    renderPage(<TitlePage kind="payable" id={aTitle().id} />);
    expect(await screen.findByText(/^R\$\s600,00 com Cartão Exemplo, em 2 parcelas$/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /^1 de 2 · fatura que vence em 05\/02\/2026/ })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/faturas/${CARD_BILL_ID}`,
    );
    expect(screen.queryByRole("button", { name: /Corrigir a baixa/ })).not.toBeInTheDocument();
  });

  it("shows why the purchase can't be reversed", async () => {
    const message = "A fatura que vence em 05/02/2026 já tem pagamento. Estorne o pagamento da fatura antes.";
    serveTitle(() => ({ ...aTitle({ amount: 60_000, has_settlements: true }), settlements: [purchase] }) as never);
    server.use(
      http.delete("/settlements/{id}", ({ response }) =>
        response(422).json(errorBody("card_bill_has_payment", message)),
      ),
    );
    renderPage(<TitlePage kind="payable" id={aTitle().id} />);
    expect(await screen.findByText("Com Cartão Exemplo, em 2 parcelas")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Estornar a baixa/ }));
    const dialog = within(await screen.findByRole("alertdialog"));
    expect(dialog.getByText(/A compra sai das faturas de Cartão Exemplo/)).toBeInTheDocument();
    await giveReason();
    await userEvent.click(dialog.getByRole("button", { name: "Estornar baixa" }));
    expect(await dialog.findByText(message)).toBeInTheDocument();
  });
});
