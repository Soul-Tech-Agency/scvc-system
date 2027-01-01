import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { ACCOUNT_TOTALS, aCard, aCashBox, anAccount } from "../test/factories";
import { renderPage, serveAccounts } from "../test/helpers";
import { AccountsPage } from "./accounts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const negative = anAccount({
  id: "01960000-0000-7000-8000-0000000000f3",
  name: "Itaú Reserva",
  bank: { bank_code: "341", branch: "0911", number: "55012-3" },
  balance: -480_000,
});

async function openMenu(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações da conta ${name}` }));
  return screen.findByRole("menu");
}

describe("AccountsPage", () => {
  it("lists the accounts with their type, bank, and balance, and the total of the page", async () => {
    const served = serveAccounts([anAccount(), aCashBox(), negative]);
    renderPage(<AccountsPage />);

    const table = await screen.findByRole("table", { name: "Lista de contas e caixa" });
    expect(served.queries[0]?.get("per_page")).toBe("100");
    expect(screen.getByText("3 contas · Saldo total R$ 128.400,00")).toBeInTheDocument();
    const rows = within(table).getAllByRole("row");
    expect(within(rows[0]).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Conta",
      "Tipo",
      "Banco",
      "Saldo",
      "Ações",
    ]);
    expect(within(rows[1]).getByRole("link", { name: "Sicredi Principal" })).toHaveAttribute(
      "href",
      "/financeiro/contas/01960000-0000-7000-8000-0000000000f1",
    );
    expect(within(rows[1]).getByText("Banco")).toBeInTheDocument();
    expect(within(rows[1]).getByText("748 · Ag. 0101 · 12345-6")).toBeInTheDocument();
    expect(within(rows[1]).getByText("R$ 120.000,00")).toBeInTheDocument();
    expect(within(rows[2]).getByText("Caixa")).toBeInTheDocument();
    expect(within(rows[2]).getByText("não informado")).toBeInTheDocument();
    const balance = within(rows[3]).getByText("−R$ 4.800,00");
    expect(balance).toHaveClass("text-destructive");
    expect(screen.getByRole("link", { name: "Nova conta" })).toHaveAttribute("href", "/financeiro/contas/nova");
  });

  it("lists a card as Cartão and shows its negative balance like any other", async () => {
    serveAccounts([aCard()]);
    renderPage(<AccountsPage />);
    const table = await screen.findByRole("table", { name: "Lista de contas e caixa" });
    const row = within(table).getAllByRole("row")[1];
    expect(within(row).getByText("Cartão")).toBeInTheDocument();
    expect(within(row).getByText("não informado")).toBeInTheDocument();
    expect(within(row).getByText("−R$ 3.500,00")).toHaveClass("text-destructive");
  });

  it("shows the company's total when the accounts do not fit one page", async () => {
    serveAccounts([anAccount()], 120);
    renderPage(<AccountsPage />);
    expect(await screen.findByText("120 contas · Saldo total R$ 120.000,00")).toBeInTheDocument();
  });

  it("keeps what is owed on the cards apart from the total", async () => {
    serveAccounts([anAccount(), aCard({ has_bills: true })]);
    renderPage(<AccountsPage />);
    expect(
      await screen.findByText("2 contas · Saldo total R$ 120.000,00 · Total devido nos cartões R$ 3.500,00"),
    ).toBeInTheDocument();
  });

  it("shows four skeleton rows while the first page loads", async () => {
    server.use(http.get("/accounts", () => new Promise(() => undefined)));
    renderPage(<AccountsPage />);
    expect(screen.getByRole("heading", { level: 1, name: "Contas e caixa" })).toBeInTheDocument();
    expect(screen.getAllByTestId("loading-row")).toHaveLength(4);
  });

  it("invites the creator to register the first account", async () => {
    serveAccounts([]);
    renderPage(<AccountsPage />);
    expect(await screen.findByRole("heading", { name: "Nenhuma conta cadastrada" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Cadastre as contas bancárias, os caixas e os cartões da companhia. As baixas, as transferências e os lançamentos usam essas contas.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar conta" })).toHaveAttribute(
      "href",
      "/financeiro/contas/nova",
    );
  });

  it("shows the empty sentence without buttons to a reader", async () => {
    serveAccounts([]);
    renderPage(<AccountsPage />, { membership: restrictedTo("account:read") });
    expect(await screen.findByRole("heading", { name: "Nenhuma conta cadastrada" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar conta" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Nova conta" })).not.toBeInTheDocument();
  });

  it("shows the API's message with a retry when the list fails", async () => {
    let calls = 0;
    server.use(
      http.get("/accounts", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({
              data: [anAccount()],
              meta: { page: 1, per_page: 100, total: 1, totals: ACCOUNT_TOTALS },
            });
      }),
    );
    renderPage(<AccountsPage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("link", { name: "Sicredi Principal" })).toBeInTheDocument();
  });

  it("closes the page to a member without account:read or when the API answers 403", async () => {
    const { unmount } = renderPage(<AccountsPage />, { membership: restrictedTo("transaction:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    unmount();

    server.use(
      http.get("/accounts", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<AccountsPage />);
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("links to the removed accounts for whoever may remove one", async () => {
    serveAccounts([anAccount()]);
    const { unmount } = renderPage(<AccountsPage />, { membership: restrictedTo("account:read", "account:delete") });
    expect(await screen.findByRole("link", { name: "Contas removidas" })).toHaveAttribute(
      "href",
      "/financeiro/contas/removidas",
    );
    unmount();

    renderPage(<AccountsPage />, { membership: restrictedTo("account:read", "account:update") });
    expect(await screen.findByRole("link", { name: "Sicredi Principal" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Contas removidas" })).not.toBeInTheDocument();
  });

  it("shows the accounts when the API sends no totals, or none for the cards", async () => {
    let totals: object | undefined = undefined;
    server.use(
      rawHttp.get(`${API_URL}/accounts`, () =>
        HttpResponse.json({ data: [anAccount()], meta: { page: 1, per_page: 100, total: 1, totals } }),
      ),
    );
    const { unmount } = renderPage(<AccountsPage />);
    expect(await screen.findByRole("link", { name: "Sicredi Principal" })).toBeInTheDocument();
    expect(screen.getByText("1 conta")).toBeInTheDocument();
    unmount();
    totals = { balance: 12_000_000 };
    renderPage(<AccountsPage />);
    expect(await screen.findByText("1 conta · Saldo total R$ 120.000,00")).toBeInTheDocument();
  });

  it("leaves Transferir out when the other account is a credit card", async () => {
    serveAccounts([anAccount(), aCard({ has_bills: true })]);
    renderPage(<AccountsPage />);
    const menu = await openMenu("Sicredi Principal");
    expect(within(menu).queryByRole("menuitem", { name: "Transferir" })).not.toBeInTheDocument();
  });

  it("offers the row actions the owner may use, in the spec's order", async () => {
    serveAccounts([anAccount({ balance: 0 }), aCashBox()]);
    renderPage(<AccountsPage />);
    const menu = await openMenu("Sicredi Principal");
    const items = within(menu).getAllByRole("menuitem");
    expect(items.map((item) => item.textContent)).toEqual([
      "Ver lançamentos",
      "Transferir",
      "Editar",
      "Ver histórico",
      "Remover",
    ]);
    expect(items[0]).toHaveAttribute("href", "/financeiro/lancamentos?conta=01960000-0000-7000-8000-0000000000f1");
    expect(items[1]).toHaveAttribute(
      "href",
      "/financeiro/lancamentos/novo?tipo=transferencia&conta=01960000-0000-7000-8000-0000000000f1",
    );
    expect(items[3]).toHaveAttribute(
      "href",
      "/auditoria/alteracoes?entidade=account&registro=01960000-0000-7000-8000-0000000000f1",
    );
  });

  it("keeps a reader to Ver, and leaves Transferir out with a single account", async () => {
    serveAccounts([anAccount()]);
    renderPage(<AccountsPage />, { membership: restrictedTo("account:read", "transaction:create") });
    const menu = await openMenu("Sicredi Principal");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver"]);
  });

  it("disables Remover with its reason while the balance is not zero", async () => {
    serveAccounts([anAccount()]);
    renderPage(<AccountsPage />);
    const menu = await openMenu("Sicredi Principal");
    const remove = within(menu).getByRole("menuitem", { name: /Remover/ });
    expect(remove).toHaveAttribute("aria-disabled", "true");
    expect(remove).toHaveAccessibleDescription("Zere o saldo antes.");
    await userEvent.click(remove);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("removes an account with a zero balance and returns the focus to the heading", async () => {
    let removed = false;
    server.use(
      http.get("/accounts", ({ response }) =>
        response(200).json({
          data: removed ? [] : [aCashBox({ balance: 0 })],
          meta: { page: 1, per_page: 100, total: removed ? 0 : 1, totals: ACCOUNT_TOTALS },
        }),
      ),
      http.delete("/accounts/{id}", ({ response }) => {
        removed = true;
        return response(200).json({ data: aCashBox() });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<AccountsPage />);
    const menu = await openMenu("Caixa da balança");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Remover a conta Caixa da balança?" });
    expect(
      within(dialog).getByText(
        "Ela sai da lista de contas. Só é possível com o saldo zerado. Os lançamentos que ela teve continuam no histórico. Se precisar dela de novo, restaure em “Contas removidas”.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Conta removida."));
    expect(await screen.findByRole("heading", { name: "Nenhuma conta cadastrada" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });

  it("says under the name until when the account is closed", async () => {
    serveAccounts([anAccount({ last_closed_month: "2026-09" }), aCashBox()]);
    renderPage(<AccountsPage />);
    const rows = within(await screen.findByRole("table", { name: "Lista de contas e caixa" })).getAllByRole("row");
    expect(within(within(rows[1]).getAllByRole("cell")[0]).getByText("Fechada até 09/2026")).toBeInTheDocument();
    expect(rows[2]).not.toHaveTextContent("Fechada até");
  });

  it("tells the owner of the closed months and sends the confirmation", async () => {
    serveAccounts([anAccount({ balance: 0, last_closed_month: "2026-03" })]);
    let confirmed: string | null = null;
    server.use(
      http.delete("/accounts/{id}", ({ request, response }) => {
        confirmed = new URL(request.url).searchParams.get("confirm_closed_months");
        return response(200).json({ data: anAccount() });
      }),
    );
    renderPage(<AccountsPage />);
    const menu = await openMenu("Sicredi Principal");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));

    const dialog = await screen.findByRole("alertdialog");
    expect(
      within(dialog).getByText(
        "Esta conta tem meses fechados até 03/2026. Removida, ela sai do fechamento. O histórico fica guardado.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(confirmed).toBe("true"));
  });

  it("does not let a member remove an account with closed months", async () => {
    serveAccounts([anAccount({ balance: 0, last_closed_month: "2026-03" })]);
    renderPage(<AccountsPage />, { membership: restrictedTo("account:read", "account:delete") });
    const menu = await openMenu("Sicredi Principal");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));

    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText(/Só um dono pode removê-la\./)).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Remover" })).toBeDisabled();
  });

  it("explains a refusal for balance inside the dialog", async () => {
    serveAccounts([anAccount({ balance: 0 })]);
    server.use(
      http.delete("/accounts/{id}", ({ response }) =>
        response(422).json(
          errorBody("account_has_balance", "A conta ainda tem saldo. Zere o saldo antes de remover."),
        ),
      ),
    );
    renderPage(<AccountsPage />);
    const menu = await openMenu("Sicredi Principal");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A conta ainda tem saldo. Zere o saldo antes de remover.");
    expect(alert).toHaveTextContent("Zere o saldo com uma transferência ou um lançamento e tente de novo.");
    expect(within(alert).getByRole("link", { name: "Ver lançamentos" })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos?conta=01960000-0000-7000-8000-0000000000f1",
    );
  });

  it("lists each account as a row on a phone", async () => {
    setViewportWidth(360);
    serveAccounts([anAccount({ last_closed_month: "2026-09" }), aCashBox()]);
    renderPage(<AccountsPage />);
    const list = await screen.findByRole("list", { name: "Lista de contas e caixa" });
    const items = within(list).getAllByRole("listitem");
    expect(within(items[0]).getByRole("link", { name: "Sicredi Principal" })).toBeInTheDocument();
    expect(within(items[0]).getByText("Banco 748 · Ag. 0101 · 12345-6")).toBeInTheDocument();
    expect(within(items[0]).getByText("Fechada até 09/2026")).toBeInTheDocument();
    expect(items[1]).not.toHaveTextContent("Fechada até");
    expect(within(items[0]).getByText("R$ 120.000,00")).toBeInTheDocument();
    expect(within(items[1]).getByText("Caixa")).toBeInTheDocument();
    expect(within(items[1]).getByRole("button", { name: "Ações da conta Caixa da balança" })).toBeInTheDocument();
  });
});
