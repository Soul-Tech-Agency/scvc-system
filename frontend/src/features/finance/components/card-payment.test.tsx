import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import {
  ACCOUNT_ID,
  CASH_ID,
  DEBIT_CARD_ID,
  TITLE_ID,
  aCashBox,
  aDebitCard,
  aSettlement,
  aTitle,
  aTransaction,
  anAccount,
  anInstallment,
} from "../test/factories";
import { serveSettlementUpdate } from "../test/correction";
import { renderPage, serveAccounts, serveCards, serveTitle, serveTransactions } from "../test/helpers";
import { SettlementDialog } from "./settlement-dialog";
import { TitlePage } from "./title-page";
import { TransactionsPage } from "./transactions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const OTHER_CARD = "01960000-0000-7000-8000-0000000000c6";
const otherCard = aDebitCard({
  id: OTHER_CARD,
  name: "Cartão do posto",
  bank_account_id: CASH_ID,
  bank_account_name: "Outro banco",
});
const otherBank = aCashBox({ name: "Outro banco", kind: "bank", bank: { bank_code: "001", branch: "1", number: "2" } });
const mark = { id: DEBIT_CARD_ID, name: "Cartão da oficina", kind: "debit" };

function openDialog(kind: "payable" | "receivable" = "payable") {
  renderPage(<SettlementDialog open onOpenChange={() => undefined} title={aTitle({ kind })} />);
  return screen.findByRole("dialog");
}

async function pick(dialog: HTMLElement, label: string, option: RegExp) {
  await userEvent.click(within(dialog).getByRole("combobox", { name: label }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

describe("paying with a debit card", () => {
  it.each([
    ["payable", "Pagar com", "Sai da conta"],
    ["receivable", "Receber na conta", "Entra na conta"],
  ] as const)("a %s sends the card and its bank account", async (kind, label, net) => {
    serveAccounts([anAccount()]);
    serveCards([aDebitCard()]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/settlements", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aSettlement({ card: mark }) });
      }),
    );
    const dialog = await openDialog(kind);

    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: label })).toHaveFocus());
    await userEvent.click(within(dialog).getByRole("combobox", { name: label }));
    const option = await screen.findByRole("option", { name: /Cartão da oficina/ });
    expect(option).toHaveTextContent("Débito em Sicredi Principal");
    expect(screen.getByRole("group", { name: "Cartões" })).toContainElement(option);
    await userEvent.click(option);
    expect(within(dialog).getAllByText(new RegExp(`^${net} Sicredi Principal: `))[0]).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ account_id: ACCOUNT_ID, card_id: DEBIT_CARD_ID });
  });

  it("asks for the card again when it debits another account now", async () => {
    const message = "Este cartão debita de outra conta agora. Escolha o cartão de novo.";
    serveAccounts([anAccount(), otherBank]);
    const cards = serveCards([aDebitCard()]);
    server.use(http.post("/settlements", ({ response }) => response(409).json(errorBody("card_account_changed", message))));
    const dialog = await openDialog();
    await pick(dialog, "Pagar com", /Cartão da oficina/);
    const before = cards.queries.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    const field = within(dialog).getByRole("combobox", { name: "Pagar com" });
    await waitFor(() => expect(field).toHaveAccessibleDescription(message));
    expect(field).toHaveTextContent("Escolha a conta ou o cartão");
    await waitFor(() => expect(cards.queries.length).toBeGreaterThan(before));
  });

  it("sends no card when an account is chosen after a card", async () => {
    serveAccounts([anAccount(), otherBank]);
    serveCards([aDebitCard()]);
    const bodies: Record<string, unknown>[] = [];
    server.use(
      http.post("/settlements", async ({ request, response }) => {
        bodies.push((await request.json()) as Record<string, unknown>);
        return response(201).json({ data: aSettlement() });
      }),
    );
    const dialog = await openDialog();
    await pick(dialog, "Pagar com", /Cartão da oficina/);
    await pick(dialog, "Pagar com", /^Outro banco/);
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0].account_id).toBe(CASH_ID);
    expect(bodies[0]).not.toHaveProperty("card_id");
  });

  it("stays open and asks for another choice when the card was removed while paying", async () => {
    serveAccounts([anAccount(), otherBank]);
    const cards = serveCards([aDebitCard()]);
    server.use(
      http.get("/titles/{id}", ({ response }) => response(200).json({ data: aTitle() })),
      http.post("/settlements", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    const onOpenChange = vi.fn();
    const said = vi.spyOn(notify, "error");
    renderPage(<SettlementDialog open onOpenChange={onOpenChange} title={aTitle()} />);
    const dialog = await screen.findByRole("dialog");
    await pick(dialog, "Pagar com", /Cartão da oficina/);
    const before = cards.queries.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    const field = within(dialog).getByRole("combobox", { name: "Pagar com" });
    await waitFor(() =>
      expect(field).toHaveAccessibleDescription("Esta conta não está disponível para esta companhia."),
    );
    expect(onOpenChange).not.toHaveBeenCalled();
    expect(said).not.toHaveBeenCalled();
    await waitFor(() => expect(cards.queries.length).toBeGreaterThan(before));
  });

  it("asks for an account or a card only when there is a card", async () => {
    serveAccounts([anAccount(), otherBank]);
    serveCards([aDebitCard()]);
    const dialog = await openDialog();
    const field = within(dialog).getByRole("combobox", { name: "Pagar com" });
    await waitFor(() => expect(field).toHaveTextContent("Escolha a conta ou o cartão"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    await waitFor(() => expect(field).toHaveAccessibleDescription("Escolha a conta ou o cartão."));
  });

  it("asks for an account when there is no card", async () => {
    serveAccounts([anAccount(), otherBank]);
    serveCards([]);
    const dialog = await openDialog();
    const field = within(dialog).getByRole("combobox", { name: "Pagar com" });
    await waitFor(() => expect(field).toHaveFocus());
    expect(field).toHaveTextContent("Escolha a conta");
    expect(field).not.toHaveTextContent("cartão");
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    await waitFor(() => expect(field).toHaveAccessibleDescription("Escolha a conta."));
  });

  it("keeps the focus where the person types when the cards arrive late", async () => {
    serveAccounts([anAccount(), otherBank]);
    let release = () => {};
    const late = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.get("/cards", async ({ response }) => {
        await late;
        return response(200).json({ data: [aDebitCard()], meta: { page: 1, per_page: 100, total: 1 } });
      }),
    );
    const dialog = await openDialog();
    const value = within(dialog).getByRole("textbox", { name: "Valor pago" });
    await userEvent.clear(value);
    await userEvent.type(value, "9");
    release();
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Pagar com" })).toHaveTextContent("Escolha a conta ou o cartão"),
    );
    expect(value).toHaveFocus();
    await userEvent.keyboard("0000");
    expect(value).toHaveValue("900,00");
  });

  it("says when the cards could not be read and still pays from an account", async () => {
    serveAccounts([anAccount(), otherBank]);
    server.use(http.get("/cards", ({ response }) => response(500).json(errorBody("internal", "Erro interno."))));
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Pagar com" }));
    expect(await screen.findByRole("option", { name: "Não foi possível carregar os cartões." })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    expect(screen.getByRole("option", { name: /Sicredi Principal/ })).toBeInTheDocument();
  });
});

describe("the card of a payment", () => {
  const paid = aSettlement({ card: mark, amount: 100_000, net: 100_000, settled_on: "2026-09-25" });
  const title = aTitle({
    amount: 184_000,
    settled_amount: 100_000,
    open_amount: 84_000,
    status: "partial",
    has_settlements: true,
    version: 4,
    installments: [anInstallment({ number: 1, amount: 184_000, settled: 100_000, open: 84_000, status: "partial" })],
    settlements: [paid],
  });

  async function edit(settlement = paid, cards = [aDebitCard(), otherCard]) {
    serveAccounts([anAccount(), otherBank]);
    serveCards(cards);
    serveTitle(() => ({ ...title, settlements: [settlement] }));
    const served = serveSettlementUpdate(() => settlement);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(await screen.findByRole("button", { name: "Editar a baixa de 25/09/2026" }));
    const dialog = await screen.findByRole("dialog");
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Pagar com" })).toHaveTextContent(
        settlement.card?.name ?? "Sicredi Principal",
      ),
    );
    return { dialog, served };
  }

  const save = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

  it("is named on the title", async () => {
    serveAccounts([anAccount()]);
    serveTitle(() => title);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect((await screen.findAllByText("Com Cartão da oficina"))[0]).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Sicredi Principal" })[0]).toBeInTheDocument();
  });

  it("is named on the statement line", async () => {
    serveAccounts([anAccount()]);
    serveTransactions(() => [aTransaction({ origin: "settlement", title_id: TITLE_ID, category_id: null, card: mark })]);
    renderPage(<TransactionsPage />);
    expect((await screen.findAllByText(/· Com Cartão da oficina/))[0]).toBeInTheDocument();
  });

  it("stays when only the value changes, also after the card was removed", async () => {
    const { dialog, served } = await edit(paid, []);
    const value = within(dialog).getByRole("textbox", { name: "Valor pago" });
    await userEvent.clear(value);
    await userEvent.type(value, "90000");
    await save(dialog);
    await waitFor(() => expect(served.bodies).toEqual([{ amount: 90_000, version: 4 }]));
  });

  it("changes to a card of another account", async () => {
    const { dialog, served } = await edit();
    await pick(dialog, "Pagar com", /Cartão do posto/);
    expect(within(dialog).getAllByText(/^Sai da conta Outro banco: /)[0]).toBeInTheDocument();
    await save(dialog);
    await waitFor(() => expect(served.bodies).toEqual([{ account_id: CASH_ID, card_id: OTHER_CARD, version: 4 }]));
  });

  const moved = aDebitCard({ bank_account_id: CASH_ID, bank_account_name: "Outro banco" });

  it("moves the payment when the card debits another account now and is chosen again", async () => {
    const { dialog, served } = await edit(paid, [moved]);
    await waitFor(() => expect(within(dialog).getAllByText(/^Sai da conta Sicredi Principal: /)[0]).toBeInTheDocument());
    await pick(dialog, "Pagar com", /Cartão da oficina/);
    expect(within(dialog).getAllByText(/^Sai da conta Outro banco: /)[0]).toBeInTheDocument();
    await save(dialog);
    await waitFor(() => expect(served.bodies).toEqual([{ account_id: CASH_ID, card_id: DEBIT_CARD_ID, version: 4 }]));
  });

  it("stays on its account when the card debits another one now and only the value changes", async () => {
    const { dialog, served } = await edit(paid, [moved]);
    const value = within(dialog).getByRole("textbox", { name: "Valor pago" });
    await userEvent.clear(value);
    await userEvent.type(value, "90000");
    await save(dialog);
    await waitFor(() => expect(served.bodies).toEqual([{ amount: 90_000, version: 4 }]));
  });

  it("is cleared by choosing another account", async () => {
    const { dialog, served } = await edit();
    await pick(dialog, "Pagar com", /^Outro banco/);
    await save(dialog);
    await waitFor(() => expect(served.bodies).toEqual([{ account_id: CASH_ID, version: 4 }]));
  });

  it("is cleared by choosing its own account", async () => {
    const { dialog, served } = await edit();
    await pick(dialog, "Pagar com", /^Sicredi Principal/);
    await save(dialog);
    await waitFor(() => expect(served.bodies).toEqual([{ card_id: null, version: 4 }]));
  });

  it("is added to a payment made without one", async () => {
    const { dialog, served } = await edit({ ...paid, card: null });
    await pick(dialog, "Pagar com", /Cartão da oficina/);
    await save(dialog);
    await waitFor(() => expect(served.bodies).toEqual([{ card_id: DEBIT_CARD_ID, version: 4 }]));
  });
});
