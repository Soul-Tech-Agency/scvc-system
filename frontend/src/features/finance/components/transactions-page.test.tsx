import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { periodDateParams, todayInBrasilia } from "@/lib/period";
import { aHarvest, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  ACCOUNT_ID,
  CARD_ID,
  CASH_ID,
  CONTRACT_ID,
  CREDIT_CARD_ID,
  PLANTING_ID,
  aCard,
  aCashBox,
  aCategory,
  aCreditCard,
  aPlanting,
  aTransaction,
  anAccount,
} from "../test/factories";
import {
  farmCompany,
  giveReason,
  lastQuery,
  renderPage,
  serveAccounts,
  serveCards,
  serveCategories,
  serveHarvests,
  servePlantings,
  serveTransactions,
} from "../test/helpers";
import { TransactionsPage } from "./transactions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const offered = vi.hoisted(() => ({ value: false }));
vi.mock("../lib/credit-cards", () => ({
  get CREDIT_CARDS_OFFERED() {
    return offered.value;
  },
}));

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const fee = aTransaction();
const deposit = aTransaction({
  id: "01960000-0000-7000-8000-0000000000d2",
  direction: "in",
  amount: 230_000,
  occurred_on: "2026-10-05",
  description: "Depósito de venda no balcão",
  category_id: "c2",
  category_name: "Outras receitas",
});
const settlement = aTransaction({
  id: "01960000-0000-7000-8000-0000000000d3",
  amount: 1_098_000,
  occurred_on: "2026-10-13",
  description: "Pagamento Compra de Soja",
  origin: "settlement",
  origin_id: "s1",
  category_id: "c3",
  category_name: "Compra de grão",
  title_id: "t1",
});
const transferOut = aTransaction({
  id: "01960000-0000-7000-8000-0000000000d4",
  amount: 500_000,
  occurred_on: "2026-10-10",
  description: "Transferência para o caixa",
  origin: "transfer",
  origin_id: "tr1",
  category_id: null,
  category_name: null,
  counterpart_account_id: CASH_ID,
  counterpart_account_name: "Caixa da balança",
});

const month = periodDateParams({ preset: "mes", from: null, to: null }, todayInBrasilia());

function setup(rows = [settlement, transferOut, fee, deposit], accounts = [anAccount(), aCashBox()]) {
  serveAccounts(accounts);
  serveCategories([aCategory(), aCategory({ id: "c2", name: "Outras receitas", kind: "income" })]);
  return serveTransactions(() => rows);
}

async function openMenu(description: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações do lançamento ${description}` }));
  return screen.findByRole("menu");
}

describe("TransactionsPage", () => {
  it("cuts a long description only for who can open the edit form, and the menu's name for everyone", async () => {
    const long = "a".repeat(300);
    const cut = `${"a".repeat(200)}…`;
    setup([aTransaction({ description: long, title_id: null, origin: "manual" })]);
    const editor = renderPage(<TransactionsPage />);
    expect(await screen.findByText(cut)).toBeInTheDocument();
    expect(screen.queryByText(long)).not.toBeInTheDocument();
    editor.unmount();

    renderPage(<TransactionsPage />, {
      membership: restrictedTo("transaction:read", "account:read", "change_record:read"),
    });
    expect(await screen.findByText(long)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: `Ações do lançamento ${cut}` })).toBeInTheDocument();
  });

  it("shows a reversed entry's long description whole, since it has no edit form", async () => {
    const long = "a".repeat(300);
    setup([aTransaction({ description: long, title_id: null, deleted_at: "2026-10-15T12:00:00Z" })]);
    renderPage(<TransactionsPage />);
    expect(await screen.findByText(long)).toBeInTheDocument();
  });

  it("shows this month's extrato of every account, newest first", async () => {
    const served = setup();
    renderPage(<TransactionsPage />);

    const table = await screen.findByRole("table", { name: "Lançamentos das contas" });
    const query = lastQuery(served);
    expect(query.get("from")).toBe(month.from);
    expect(query.get("to")).toBe(month.to);
    expect(query.get("page")).toBe("1");
    expect(query.get("per_page")).toBe("20");
    expect(query.has("account_id")).toBe(false);
    expect(screen.getByText("4 lançamentos")).toBeInTheDocument();
    const rows = within(table).getAllByRole("row");
    expect(within(rows[0]).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Data",
      "Descrição",
      "Conta",
      "Entrada",
      "Saída",
      "Ações",
    ]);
    expect(within(rows[1]).getByRole("link", { name: "Baixa de conta a pagar" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar/t1",
    );
    expect(within(rows[1]).getByText("não se aplica")).toBeInTheDocument();
    expect(within(rows[1]).getByText("R$ 10.980,00")).toBeInTheDocument();
    expect(within(rows[2]).getByRole("link", { name: "Transferência para Caixa da balança" })).toHaveAttribute(
      "href",
      `/financeiro/lancamentos?conta=${CASH_ID}`,
    );
    expect(within(rows[3]).getByText("Manual · Outras despesas")).toBeInTheDocument();
    expect(within(rows[4]).getByText("R$ 2.300,00")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Novo lançamento" })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos/novo",
    );
    expect(screen.getByRole("link", { name: "Transferir" })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos/novo?tipo=transferencia",
    );
  });

  it("becomes the extrato of one account with its balance", async () => {
    const served = setup([fee]);
    renderPage(<TransactionsPage />, { searchParams: `?conta=${ACCOUNT_ID}` });

    const table = await screen.findByRole("table");
    expect(lastQuery(served).get("account_id")).toBe(ACCOUNT_ID);
    expect(await screen.findByText(/Conta: Sicredi Principal · Saldo atual/)).toHaveTextContent(
      "Conta: Sicredi Principal · Saldo atual R$ 120.000,00",
    );
    const headers = within(table).getAllByRole("columnheader").map((cell) => cell.textContent);
    expect(headers).toContain("Saldo");
    expect(within(table).getByText("R$ 119.962,00")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Novo lançamento" })).toHaveAttribute(
      "href",
      `/financeiro/lancamentos/novo?conta=${ACCOUNT_ID}`,
    );
  });

  it("filters by direction and category, and by the whole history", async () => {
    const served = setup([fee]);
    const updates: URLSearchParams[] = [];
    renderPage(<TransactionsPage />, {
      searchParams: "?pagina=2",
      onUrlUpdate: (event) => updates.push(event.searchParams),
    });
    await screen.findByRole("table");

    await userEvent.click(screen.getByRole("combobox", { name: "Sentido: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "Saídas" }));
    await waitFor(() => expect(lastQuery(served).get("direction")).toBe("out"));
    expect(lastQuery(served).get("page")).toBe("1");

    await userEvent.click(screen.getByRole("combobox", { name: "Categoria: Todas" }));
    expect(await screen.findByText("Despesas")).toBeInTheDocument();
    expect(screen.getByText("Receitas")).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("option", { name: "Energia" }));
    await waitFor(() => expect(lastQuery(served).get("category_id")).toBe(aCategory().id));
    expect(updates.at(-1)?.get("categoria")).toBe(aCategory().id);

    await userEvent.click(screen.getByRole("button", { name: /Período/ }));
    await userEvent.click(await screen.findByRole("radio", { name: "Todo o período" }));
    await waitFor(() => expect(lastQuery(served).has("from")).toBe(false));
    expect(lastQuery(served).has("to")).toBe(false);
  });

  it("hides the account filter and the transfer when the company has one account", async () => {
    setup([fee], [anAccount()]);
    renderPage(<TransactionsPage />);
    await screen.findByRole("table");
    expect(screen.queryByRole("combobox", { name: /^Conta:/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Transferir" })).not.toBeInTheDocument();
  });

  it("offers no transfer beside a credit card, and still filters by account", async () => {
    setup([fee], [anAccount(), aCard({ has_bills: true })]);
    renderPage(<TransactionsPage />);
    await screen.findByRole("table");
    expect(await screen.findByRole("combobox", { name: /^Conta:/ })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Transferir" })).not.toBeInTheDocument();
  });

  it("says which picker the member may not read and keeps the others", async () => {
    serveTransactions(() => [fee]);
    serveCategories([aCategory()]);
    renderPage(<TransactionsPage />, {
      membership: restrictedTo("transaction:read", "category:read"),
    });
    await screen.findByRole("table");
    expect(screen.getByText("Você não tem permissão para ver as contas. Peça a um dono a permissão “Contas e caixa: Ver”.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Categoria: Todas" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Novo lançamento" })).not.toBeInTheDocument();
  });

  it("invites to change the period when the month is empty", async () => {
    setup([]);
    renderPage(<TransactionsPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum lançamento neste período" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Cada baixa, transferência e lançamento manual aparece aqui. Escolha um período maior para ver mais.",
      ),
    ).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Novo lançamento" })).toHaveLength(2);
    await userEvent.click(screen.getByRole("button", { name: "Mudar o período" }));
    expect(await screen.findByRole("radio", { name: "Este mês" })).toBeInTheDocument();
  });

  it("offers to clear the filters when nothing matches them", async () => {
    const served = setup([]);
    renderPage(<TransactionsPage />, { searchParams: "?sentido=in" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Nenhum lançamento corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);
    await waitFor(() => expect(lastQuery(served).has("direction")).toBe(false));
  });

  it("offers Editar first on a manual lançamento and a transfer, keeping the extrato to come back to (S1)", async () => {
    setup([fee, transferOut]);
    renderPage(<TransactionsPage />, { searchParams: `?conta=${ACCOUNT_ID}` });
    let menu = await openMenu("Tarifa bancária");
    const edit = within(menu).getAllByRole("menuitem")[0];
    expect(edit).toHaveTextContent("Editar");
    expect(edit.getAttribute("href")).toMatch(new RegExp(`^/financeiro/lancamentos/${fee.id}/editar\\?voltar=`));
    await userEvent.keyboard("{Escape}");
    menu = await openMenu("Transferência para o caixa");
    expect(within(menu).getAllByRole("menuitem")[0]).toHaveTextContent("Editar");
  });

  it("does not offer Editar without transaction:update (S1, AC-9)", async () => {
    setup([fee]);
    renderPage(<TransactionsPage />, {
      membership: restrictedTo("transaction:read", "transaction:create", "transaction:delete", "account:read"),
    });
    const menu = await openMenu("Tarifa bancária");
    expect(within(menu).queryByRole("menuitem", { name: "Editar" })).not.toBeInTheDocument();
  });

  it("disables Editar on a baixa's lançamento for a member who cannot edit baixas (S1, AC-6)", async () => {
    setup([settlement]);
    renderPage(<TransactionsPage />, {
      membership: restrictedTo("transaction:read", "transaction:update", "title:read", "account:read"),
    });
    const menu = await openMenu("Pagamento Compra de Soja");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver a conta",
      "EditarVem de uma baixa: peça a quem pode corrigir a baixa.",
    ]);
    expect(within(menu).getByRole("menuitem", { name: /Editar/ })).toHaveAttribute("aria-disabled", "true");
  });

  it("says which lançamento is money kept as the customer's credit", async () => {
    setup([{ ...settlement, direction: "in", customer_credit: true }]);
    renderPage(<TransactionsPage />);
    const [link] = await screen.findAllByRole("link", { name: "Baixa de conta a receber" });
    expect(link?.parentElement).toHaveTextContent("Baixa de conta a receber · ficou como crédito do cliente");
  });

  it.each([
    ["pays", restrictedTo("transaction:read", "title:read", "account:read", "settlement:update", "settlement:delete")],
    ["sees the accounts", restrictedTo("transaction:read", "title:read", "settlement:create", "settlement:delete")],
  ])("offers Corrigir a baixa only to who also %s", async (_, membership) => {
    setup([settlement]);
    renderPage(<TransactionsPage />, { membership });
    const menu = await openMenu("Pagamento Compra de Soja");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver a conta"]);
  });

  it.each([
    ["card_bill", "Pagamento de fatura"],
    ["card_refund", "Reembolso no cartão"],
  ])("names a %s entry and leaves it to the bill", async (origin, label) => {
    setup([aTransaction({ origin, origin_id: "x1", category_id: null, category_name: null })]);
    renderPage(<TransactionsPage />);
    expect((await screen.findAllByText(label))[0]).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Ações do lançamento Tarifa bancária" })[0]);
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: "Editar" })).not.toBeInTheDocument();
    const remove = within(menu).getByRole("menuitem", { name: /^Estornar/ });
    expect(remove).toHaveAttribute("aria-disabled", "true");
    expect(remove).toHaveTextContent("É de uma fatura de cartão. Estorne pela fatura.");
  });

  it("names a customer's credit given back and leaves it to the credit", async () => {
    setup([aTransaction({ origin: "credit_return", origin_id: "x1", category_id: null, category_name: null })]);
    renderPage(<TransactionsPage />);
    expect((await screen.findAllByText("Devolução a cliente"))[0]).toBeInTheDocument();
    const menu = await openMenu("Tarifa bancária");
    expect(within(menu).queryByRole("menuitem", { name: "Editar" })).not.toBeInTheDocument();
    const remove = within(menu).getByRole("menuitem", { name: /^Estornar/ });
    expect(remove).toHaveAttribute("aria-disabled", "true");
    expect(remove).toHaveTextContent("Desfaça a devolução na conta a receber.");
  });

  it("sends who can't undo a customer's credit given back to who can", async () => {
    setup([aTransaction({ origin: "credit_return", origin_id: "x1", category_id: null, category_name: null })]);
    renderPage(<TransactionsPage />, { membership: restrictedTo("transaction:read", "transaction:delete", "title:read") });
    const menu = await openMenu("Tarifa bancária");
    expect(within(menu).getByRole("menuitem", { name: /^Estornar/ })).toHaveTextContent(
      "Peça a quem pode desfazer a devolução na conta a receber.",
    );
  });

  describe("on a credit card", () => {
    const charge = aTransaction({ account_id: CARD_ID, account_name: "Cartão Exemplo", description: "Anuidade" });
    const itemsOf = async (description: string) =>
      within(await openMenu(description))
        .getAllByRole("menuitem")
        .map((item) => item.textContent);

    it("leads a charge to the card's bills instead of editing or reversing it", async () => {
      offered.value = true;
      setup([charge]);
      serveCards([aCreditCard()]);
      renderPage(<TransactionsPage />);
      const menu = await openMenu("Anuidade");
      expect(await within(menu).findByRole("menuitem", { name: "Ver faturas" })).toHaveAttribute(
        "href",
        `/financeiro/contas/cartoes/${CREDIT_CARD_ID}/faturas`,
      );
      expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
        "Ver faturas",
        "Ver histórico",
      ]);
    });

    it("doesn't ask for the cards while credit cards are not offered", async () => {
      offered.value = false;
      setup([charge]);
      const cards = serveCards([aCreditCard()]);
      renderPage(<TransactionsPage />);
      expect(await itemsOf("Anuidade")).toEqual(["Editar", "Ver histórico", "Estornar"]);
      expect(cards.queries).toEqual([]);
    });
  });

  it("explains why a baixa's lançamento is not reversed here", async () => {
    setup([settlement]);
    renderPage(<TransactionsPage />);
    const menu = await openMenu("Pagamento Compra de Soja");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver a conta",
      "Corrigir a baixa",
      "Ver histórico",
      "EstornarVem de uma baixa: estorne a baixa na conta.",
    ]);
    expect(within(menu).getByRole("menuitem", { name: "Corrigir a baixa" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar/t1?baixa=s1",
    );
    const remove = within(menu).getByRole("menuitem", { name: /^Estornar/ });
    expect(remove).toHaveAttribute("aria-disabled", "true");
  });

  it.each([
    ["reverse a baixa", restrictedTo("transaction:read", "transaction:delete", "title:read")],
    ["open the conta", restrictedTo("transaction:read", "transaction:delete", "settlement:delete")],
  ])("sends who can't %s to who can, on a baixa's lançamento", async (_, membership) => {
    setup([settlement]);
    renderPage(<TransactionsPage />, { membership });
    const menu = await openMenu("Pagamento Compra de Soja");
    expect(within(menu).getByRole("menuitem", { name: /^Estornar/ })).toHaveTextContent(
      "EstornarVem de uma baixa: peça a quem pode estornar a baixa.",
    );
  });

  describe("a lançamento of a contract's advance", () => {
    const entryOf = (linked: boolean) => ({
      ...aTransaction({ description: "Adiantamento ao produtor" }),
      contract_advance: { contract_id: CONTRACT_ID, linked },
    });

    it.each([
      [false, "Este lançamento é de um adiantamento. Estorne o adiantamento no contrato."],
      [true, "Este lançamento é de um adiantamento. Desligue o lançamento do contrato antes."],
    ])("is not removed here, and leads to its contract (already existing: %s)", async (linked, hint) => {
      setup([entryOf(linked)]);
      renderPage(<TransactionsPage />);
      const menu = await openMenu("Adiantamento ao produtor");
      expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
        "Editar",
        "Ver o contrato",
        "Ver histórico",
        `Estornar${hint}`,
      ]);
      expect(within(menu).getByRole("menuitem", { name: "Ver o contrato" })).toHaveAttribute(
        "href",
        `/comercial/contratos/${CONTRACT_ID}`,
      );
      expect(within(menu).getByRole("menuitem", { name: /^Estornar/ })).toHaveAttribute("aria-disabled", "true");
    });

    it("leaves the link out for who can't read contracts", async () => {
      setup([entryOf(false)]);
      renderPage(<TransactionsPage />, {
        membership: restrictedTo("transaction:read", "transaction:delete", "account:read"),
      });
      const menu = await openMenu("Adiantamento ao produtor");
      expect(within(menu).queryByRole("menuitem", { name: "Ver o contrato" })).not.toBeInTheDocument();
      expect(within(menu).getByRole("menuitem", { name: /^Estornar/ })).toHaveAttribute("aria-disabled", "true");
    });

    it("shows the API's refusal while the list doesn't know it", async () => {
      const message = "Este lançamento é de um adiantamento. Estorne o adiantamento no contrato.";
      setup([fee]);
      server.use(
        http.delete("/transactions/{id}", ({ response }) =>
          response(422).json(errorBody("transaction_of_contract_advance", message)),
        ),
      );
      renderPage(<TransactionsPage />);
      const menu = await openMenu("Tarifa bancária");
      await userEvent.click(within(menu).getByRole("menuitem", { name: "Estornar" }));
      const dialog = await screen.findByRole("alertdialog");
      await giveReason();
      await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
      expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    });
  });

  it("opens the other account's extrato from a transfer", async () => {
    const served = setup([transferOut]);
    renderPage(<TransactionsPage />);
    const menu = await openMenu("Transferência para o caixa");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Ver o extrato de Caixa da balança" }));
    await waitFor(() => expect(lastQuery(served).get("account_id")).toBe(CASH_ID));
  });

  it("reverses a manual lançamento with its reason, keeps it marked and returns the focus to the heading", async () => {
    const reason = "Lançada em duplicidade.";
    const bodies: unknown[] = [];
    setup([]);
    serveTransactions(() => [
      bodies.length > 0 ? { ...fee, deleted_at: "2026-10-12T12:00:00Z", reversal_reason: reason } : fee,
    ]);
    server.use(
      http.delete("/transactions/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: fee });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<TransactionsPage />);
    const menu = await openMenu("Tarifa bancária");
    expect(screen.queryByText("Estornado")).not.toBeInTheDocument();
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Estornar" }));
    const dialog = await screen.findByRole("alertdialog", {
      name: "Estornar o lançamento “Tarifa bancária”?",
    });
    expect(
      within(dialog).getByText(
        "O saldo da conta volta ao que era, e o lançamento continua no extrato, marcado como Estornado. Esta ação não pode ser desfeita.",
      ),
    ).toBeInTheDocument();
    await giveReason(reason);
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Lançamento estornado."));
    expect(bodies).toEqual([{ reason }]);
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
    expect(await screen.findByText("Estornado")).toBeInTheDocument();
  });

  it("asks for the reason before sending, and shows the API's refusal of a short one under it", async () => {
    const message = "Escreva o motivo do estorno (pelo menos 10 caracteres).";
    const bodies: unknown[] = [];
    setup([fee]);
    server.use(
      http.delete("/transactions/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(422).json(errorBody("invalid", message, "reason"));
      }),
    );
    renderPage(<TransactionsPage />);
    const menu = await openMenu("Tarifa bancária");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Estornar" }));
    const dialog = await screen.findByRole("alertdialog");
    const confirm = within(dialog).getByRole("button", { name: "Estornar" });
    const reason = within(dialog).getByRole("textbox", { name: "Motivo do estorno" });
    const help = "Obrigatório, pelo menos 10 caracteres.";
    expect(reason).toHaveAccessibleDescription(help);

    await userEvent.click(confirm);
    expect(reason).toHaveAccessibleDescription(message);
    expect(bodies).toEqual([]);

    await giveReason("Errado");
    expect(reason).toHaveAccessibleDescription(help);
    await userEvent.click(confirm);
    await waitFor(() => expect(reason).toHaveAccessibleDescription(message));
    expect(reason).toHaveFocus();
    expect(bodies).toEqual([{ reason: "Errado" }]);
  });

  it("asks for the reversed lançamentos and shows them struck through, with why, and nothing to change", async () => {
    const served = setup([
      { ...fee, deleted_at: "2026-10-12T12:00:00Z", reversal_reason: "Lançada em duplicidade." },
      { ...transferOut, deleted_at: "2026-10-11T12:00:00Z" },
      deposit,
    ]);
    renderPage(<TransactionsPage />);

    const table = await screen.findByRole("table", { name: "Lançamentos das contas" });
    expect(lastQuery(served).get("include_reversed")).toBe("true");
    const [, explained, unexplained, live] = within(table).getAllByRole("row");
    expect(within(explained).getByText("Estornado")).toBeInTheDocument();
    expect(within(explained).getByText("em 12/10/2026. Motivo: Lançada em duplicidade.")).toBeInTheDocument();
    expect(within(explained).getByText("R$ 38,00")).toHaveClass("line-through");
    expect(within(unexplained).getByText("em 11/10/2026")).toBeInTheDocument();
    expect(within(live).queryByText("Estornado")).not.toBeInTheDocument();
    expect(within(live).getByText("R$ 2.300,00")).not.toHaveClass("line-through");

    const menu = await openMenu("Transferência para o caixa");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver o extrato de Caixa da balança",
      "Ver histórico",
    ]);
  });

  describe("a payroll line the member may not see (#158)", () => {
    const reader = restrictedTo(
      "transaction:read",
      "transaction:update",
      "transaction:delete",
      "title:read",
      "change_record:read",
      "account:read",
      "category:read",
    );
    const hidden = aTransaction({
      id: "01960000-0000-7000-8000-0000000000e7",
      amount: 300_000,
      occurred_on: "2026-10-05",
      description: "Pagamento de pessoal",
      category_id: null,
      category_name: null,
      payroll_hidden: true,
    });

    it.each<[string, Partial<typeof hidden>]>([
      ["a baixa", { origin: "settlement" }],
      ["a manual lançamento", {}],
      [
        "another company's payment",
        { origin: "intercompany", intercompany: { payment_id: "p1", company_name: "Fazenda Exemplo", refund_id: null } },
      ],
    ])("keeps the date, the account and the amount of %s, with no origin, link or menu", async (_, origin) => {
      setup([{ ...hidden, ...origin }, fee]);
      renderPage(<TransactionsPage />, { membership: reader });

      const table = await screen.findByRole("table", { name: "Lançamentos das contas" });
      const [, row, other] = within(table).getAllByRole("row");
      expect(within(row).getAllByRole("cell")[1]).toHaveTextContent(/^Pagamento de pessoal$/);
      expect(within(row).getByText("R$ 3.000,00")).toBeInTheDocument();
      expect(within(row).queryByRole("link")).not.toBeInTheDocument();
      expect(within(row).queryByRole("button")).not.toBeInTheDocument();
      expect(within(other).getByRole("button", { name: "Ações do lançamento Tarifa bancária" })).toBeInTheDocument();
    });

    it("shows the same on a phone, with the balance", async () => {
      setViewportWidth(360);
      setup([{ ...hidden, origin: "settlement" }]);
      renderPage(<TransactionsPage />, { membership: reader, searchParams: `?conta=${ACCOUNT_ID}` });

      const list = await screen.findByRole("list", { name: "Lançamentos das contas" });
      const item = within(list).getByRole("listitem");
      expect(within(item).getByText("Pagamento de pessoal")).toBeInTheDocument();
      expect(within(item).getByText("−R$ 3.000,00")).toBeInTheDocument();
      expect(within(item).getByText(/^Saldo/)).toHaveTextContent("Saldo R$ 119.962,00");
      expect(item).not.toHaveTextContent("Baixa de conta a pagar");
      expect(within(item).queryByRole("button")).not.toBeInTheDocument();
    });
  });

  it("names both sides when reversing a transfer", async () => {
    setup([transferOut]);
    server.use(http.delete("/transactions/{id}", ({ response }) => response(200).json({ data: transferOut })));
    const success = vi.spyOn(notify, "success");
    renderPage(<TransactionsPage />);
    const menu = await openMenu("Transferência para o caixa");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Estornar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a transferência?" });
    expect(
      within(dialog).getByText(
        "Os dois lados são estornados: a saída de Sicredi Principal e a entrada em Caixa da balança. Os dois saldos voltam ao que eram, e os dois lançamentos continuam no extrato, marcados como Estornado. Esta ação não pode ser desfeita.",
      ),
    ).toBeInTheDocument();
    await giveReason();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Transferência estornada."));
  });

  it.each([
    ["who can reverse the baixa", undefined, "estorne a baixa na página da conta."],
    [
      "who can't",
      restrictedTo("transaction:read", "transaction:delete", "account:read"),
      "peça a quem pode estornar a baixa na página da conta.",
    ],
  ])("shows the refusal of a baixa's lançamento inside the dialog, to %s", async (_, membership, step) => {
    setup([fee]);
    server.use(
      http.delete("/transactions/{id}", ({ response }) =>
        response(422).json(
          errorBody("transaction_from_settlement", "Este lançamento é de uma baixa: estorne a baixa para removê-lo."),
        ),
      ),
    );
    renderPage(<TransactionsPage />, { membership });
    const menu = await openMenu("Tarifa bancária");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Estornar" }));
    const dialog = await screen.findByRole("alertdialog");
    await giveReason();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Este lançamento é de uma baixa: estorne a baixa para removê-lo.");
    expect(alert).toHaveTextContent(`Para desfazer este lançamento, ${step}`);
  });

  it("shows the refusal of a closed month inside the dialog, with the reason kept", async () => {
    const message = "O mês de março de 2026 está fechado.";
    setup([fee]);
    server.use(
      http.delete("/transactions/{id}", ({ response }) => response(422).json(errorBody("period_closed", message))),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<TransactionsPage />);
    const menu = await openMenu("Tarifa bancária");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Estornar" }));
    const dialog = await screen.findByRole("alertdialog");
    await giveReason("Digitada duas vezes.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).getByRole("textbox", { name: "Motivo do estorno" })).toHaveValue("Digitada duas vezes.");
    expect(error).not.toHaveBeenCalled();
  });

  it("closes the page without transaction:read", () => {
    renderPage(<TransactionsPage />, { membership: restrictedTo("account:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("writes the sign of each amount on a phone and moves the filters to the sheet", async () => {
    setViewportWidth(360);
    setup([fee, deposit, { ...fee, id: "reversed", deleted_at: "2026-10-12T12:00:00Z" }]);
    renderPage(<TransactionsPage />, { searchParams: `?conta=${ACCOUNT_ID}` });
    const list = await screen.findByRole("list", { name: "Lançamentos das contas" });
    const items = within(list).getAllByRole("listitem");
    expect(within(items[0]).getByText("−R$ 38,00")).toBeInTheDocument();
    expect(within(items[1]).getByText("+R$ 2.300,00")).toBeInTheDocument();
    expect(within(items[0]).getByText(/^Saldo/)).toHaveTextContent("Saldo R$ 119.962,00");
    expect(within(items[2]).getByText("−R$ 38,00")).toHaveClass("line-through");
    expect(within(items[2]).getByText("Estornado")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /^Conta:/ })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Filtros (1)" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Conta: .* \(remover filtro\)$/ })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Sentido: Todos" })).not.toBeInTheDocument();
  });
});

describe("TransactionsPage talhão", () => {
  const harvested = aTransaction({
    description: "Colheita terceirizada",
    planting_id: PLANTING_ID,
    planting_name: "Talhão A · Soja 2025/26",
  });

  function farmSetup() {
    serveHarvests([aHarvest()]);
    servePlantings([aPlanting()]);
    return setup([harvested]);
  }

  it("shows the talhão on the second line and filters by it on a farm", async () => {
    const served = farmSetup();
    renderPage(<TransactionsPage />, { company: farmCompany });
    const table = await screen.findByRole("table", { name: "Lançamentos das contas" });
    expect(within(table).getByText("Manual · Outras despesas · Talhão A · Soja 2025/26")).toBeInTheDocument();

    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    expect(await screen.findByRole("combobox", { name: "Safra: Soja 2025/26" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("combobox", { name: "Talhão: Todos" }));
    expect(await screen.findByRole("option", { name: "Todos" })).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("option", { name: /^Talhão A/ }));
    await waitFor(() => expect(lastQuery(served).get("planting_id")).toBe(PLANTING_ID));
  });

  it("opened from a link, filters by the talhão with a chip that removes it", async () => {
    const served = farmSetup();
    renderPage(<TransactionsPage />, { company: farmCompany, searchParams: `?plantio=${PLANTING_ID}` });
    await waitFor(() => expect(lastQuery(served).get("planting_id")).toBe(PLANTING_ID));
    await userEvent.click(await screen.findByRole("button", { name: "Só deste talhão (remover filtro)" }));
    await waitFor(() => expect(lastQuery(served).get("planting_id")).toBeNull());
  });

  it("has no talhão filter for a grain merchant", async () => {
    const served = farmSetup();
    renderPage(<TransactionsPage />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("table", { name: "Lançamentos das contas" });
    expect(screen.queryByRole("combobox", { name: /^Talhão/ })).not.toBeInTheDocument();
    expect(lastQuery(served).get("planting_id")).toBeNull();
  });
});
