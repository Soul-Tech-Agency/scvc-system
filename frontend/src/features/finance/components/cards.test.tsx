import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { ACCOUNT_ID, DEBIT_CARD_ID, aCashBox, aDebitCard, anAccount } from "../test/factories";
import { renderPage, serveAccounts, serveCards } from "../test/helpers";
import { AccountsPage } from "./accounts-page";
import { CardCreatePage, CardEditPage } from "./card-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const OTHER_BANK = "01960000-0000-7000-8000-0000000000f7";
const other = anAccount({ id: OTHER_BANK, name: "Outro banco", balance: 0 });

function captureCards() {
  const bodies: unknown[] = [];
  server.use(
    http.post("/cards", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ data: aDebitCard() });
    }),
    http.patch("/cards/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json({ data: aDebitCard({ version: 4 }) });
    }),
  );
  return bodies;
}

const field = (name: string) => screen.getByRole("textbox", { name });

async function fill(name: string, brand: string, digits: string) {
  await userEvent.type(field("Nome"), name);
  await userEvent.type(field("Bandeira"), brand);
  await userEvent.type(field("4 últimos dígitos"), digits);
}

async function chooseBank(name: RegExp) {
  await userEvent.click(screen.getByRole("combobox", { name: "Conta do débito" }));
  await userEvent.click(await screen.findByRole("option", { name }));
}

describe("the cards in Contas e caixa", () => {
  it("lists a debit card with the account it debits in place of a balance", async () => {
    serveAccounts([anAccount()]);
    serveCards([aDebitCard()]);
    renderPage(<AccountsPage />);

    const table = await screen.findByRole("table", { name: "Lista de cartões" });
    const row = within(table).getAllByRole("row")[1];
    expect(within(row).getByRole("link", { name: "Cartão da oficina" })).toHaveAttribute(
      "href",
      `/financeiro/contas/cartoes/${DEBIT_CARD_ID}`,
    );
    expect(within(row).getByText("Cartão de débito")).toBeInTheDocument();
    expect(within(row).getByText("Bandeira Exemplo · final 0042")).toBeInTheDocument();
    expect(within(row).getByText("Débito em Sicredi Principal")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Novo cartão" })).toHaveAttribute(
      "href",
      "/financeiro/contas/cartoes/novo",
    );
    expect(await screen.findByText("1 conta · Saldo total R$ 120.000,00")).toBeInTheDocument();
  });

  it("shows no section without cards, and no button to a reader", async () => {
    serveAccounts([anAccount()]);
    renderPage(<AccountsPage />, { membership: restrictedTo("account:read") });
    await screen.findByRole("table", { name: "Lista de contas e caixa" });
    expect(screen.queryByRole("heading", { name: "Cartões" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Novo cartão" })).not.toBeInTheDocument();
  });

  it("removes a card on a phone after the confirmation", async () => {
    setViewportWidth(360);
    let rows = [aDebitCard()];
    serveAccounts([anAccount()]);
    server.use(
      http.get("/cards", ({ response }) =>
        response(200).json({ data: rows, meta: { page: 1, per_page: 100, total: rows.length } }),
      ),
      http.delete("/cards/{id}", ({ response }) => {
        rows = [];
        return response(204).empty();
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<AccountsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações do cartão Cartão da oficina" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover Cartão da oficina?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Cartão removido."));
    await waitFor(() => expect(screen.queryByRole("heading", { name: "Cartões" })).not.toBeInTheDocument());
  });

  it("confirms the closed months on the second click", async () => {
    serveAccounts([anAccount()]);
    const sent: (string | null)[] = [];
    server.use(
      http.get("/cards", ({ response }) =>
        response(200).json({ data: [aDebitCard()], meta: { page: 1, per_page: 100, total: 1 } }),
      ),
      http.delete("/cards/{id}", ({ request, response }) => {
        sent.push(new URL(request.url).searchParams.get("confirm_closed_months"));
        return sent.length === 1
          ? response(422).json(errorBody("account_has_closed_months", "Esta conta tem meses fechados até 03/2026."))
          : response(204).empty();
      }),
    );
    renderPage(<AccountsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do cartão Cartão da oficina" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await within(dialog).findByText(/clique em Remover de novo/);
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(sent).toEqual([null, "true"]));
  });

  it("shows why an account a card debits is not removed", async () => {
    const message = "Esta conta está ligada ao cartão Cartão da oficina. Troque a conta do cartão antes.";
    serveAccounts([anAccount({ balance: 0 })]);
    server.use(http.delete("/accounts/{id}", ({ response }) => response(422).json(errorBody("account_has_card", message))));
    renderPage(<AccountsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da conta Sicredi Principal" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
  });
});

describe("the card form", () => {
  it("registers a debit card on one of the bank accounts", async () => {
    serveAccounts([anAccount(), aCashBox()]);
    const bodies = captureCards();
    renderPage(<CardCreatePage />);

    await waitFor(() => expect(field("Nome")).toHaveFocus());
    await fill("Cartão da oficina", "Bandeira Exemplo", "0042");
    await userEvent.click(screen.getByRole("combobox", { name: "Conta do débito" }));
    expect(await screen.findByRole("option", { name: /Sicredi Principal/ })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /Caixa da balança/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("option", { name: /Sicredi Principal/ }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar cartão" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/contas"));
    expect(bodies).toEqual([
      {
        kind: "debit",
        name: "Cartão da oficina",
        brand: "Bandeira Exemplo",
        last_digits: "0042",
        bank_account_id: ACCOUNT_ID,
      },
    ]);
  });

  it("asks for every field and refuses more than the last digits and numbers in the brand", async () => {
    serveAccounts([anAccount()]);
    const bodies = captureCards();
    renderPage(<CardCreatePage />);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar cartão" }));

    expect(await screen.findByText("Informe o nome do cartão.")).toBeInTheDocument();
    expect(screen.getByText("Informe a bandeira do cartão.")).toBeInTheDocument();
    expect(screen.getByText("Informe os 4 últimos dígitos do cartão.")).toBeInTheDocument();
    expect(screen.getByText("Escolha a conta do débito.")).toBeInTheDocument();

    await fill("Cartão", "Bandeira 2", "4111 1111 1111 1111");
    await userEvent.tab();
    expect(await screen.findByText("A bandeira não pode ter números.")).toBeInTheDocument();
    expect(
      await screen.findByText("Não digite o número inteiro do cartão. Use só os 4 últimos dígitos."),
    ).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("puts a taken name on its field", async () => {
    const taken = "Já existe uma conta ou um cartão com este nome nesta companhia.";
    serveAccounts([anAccount()]);
    server.use(http.post("/cards", ({ response }) => response(409).json(errorBody("account_name_in_use", taken))));
    renderPage(<CardCreatePage />);
    await fill("Sicredi Principal", "Bandeira", "0042");
    await chooseBank(/Sicredi Principal/);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar cartão" }));
    await waitFor(() => expect(field("Nome")).toHaveAccessibleDescription(taken));
  });

  it("sends only what changed, with the version read", async () => {
    serveAccounts([anAccount(), other]);
    serveCards([aDebitCard({ version: 3 })]);
    const bodies = captureCards();
    renderPage(<CardEditPage id={DEBIT_CARD_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Cartão da oficina" })).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Conta do débito" })).toHaveTextContent("Sicredi Principal"),
    );
    await chooseBank(/Outro banco/);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ bank_account_id: OTHER_BANK, version: 3 }]));
  });

  it("offers to read the card again when someone else changed it", async () => {
    serveAccounts([anAccount()]);
    serveCards([aDebitCard()]);
    server.use(http.patch("/cards/{id}", ({ response }) => response(409).json(errorBody("conflict", "Mudou."))));
    renderPage(<CardEditPage id={DEBIT_CARD_ID} />);
    await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), " nova");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(
      await screen.findByText("Este cartão foi alterado por outra pessoa. Atualize e tente de novo."),
    ).toBeInTheDocument();
    serveCards([aDebitCard({ name: "Cartão do posto", version: 1 })]);
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(field("Nome")).toHaveValue("Cartão do posto"));
  });

  it("asks for the account again when it was removed while saving", async () => {
    serveAccounts([anAccount(), anAccount({ id: OTHER_BANK, name: "Outro banco" })]);
    serveCards([aDebitCard()]);
    renderPage(<CardEditPage id={DEBIT_CARD_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Cartão da oficina" });
    await chooseBank(/Outro banco/);
    const accounts = serveAccounts([anAccount()]);
    server.use(
      http.patch("/cards/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const account = screen.getByRole("combobox", { name: "Conta do débito" });
    await waitFor(() => expect(account).toHaveAccessibleDescription(/Escolha a conta do débito\./));
    expect(account).toHaveTextContent("Escolha a conta");
    await waitFor(() => expect(accounts.queries.length).toBeGreaterThan(0));
  });

  it("says when there is no bank account", async () => {
    serveAccounts([aCashBox()]);
    renderPage(<CardCreatePage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Conta do débito" }));
    expect(await screen.findByText("Nenhuma conta do tipo Banco encontrada.")).toBeInTheDocument();
  });

  it("shows the card without fields to a reader", async () => {
    serveCards([aDebitCard()]);
    renderPage(<CardEditPage id={DEBIT_CARD_ID} />, { membership: restrictedTo("account:read") });
    expect(await screen.findByText("0042")).toBeInTheDocument();
    expect(screen.getByText("Sicredi Principal")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover cartão" })).not.toBeInTheDocument();
  });
});
