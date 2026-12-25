import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { ACCOUNT_ID, aCard, aCashBox, anAccount, anAccountDetail } from "../test/factories";
import { renderPage, serveAccounts } from "../test/helpers";
import { AccountCreatePage, AccountEditPage } from "./account-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function capture(method: "post" | "patch") {
  const bodies: unknown[] = [];
  if (method === "post") {
    server.use(
      http.post("/accounts", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: anAccount() });
      }),
    );
  } else {
    server.use(
      http.patch("/accounts/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: anAccountDetail() });
      }),
    );
  }
  return bodies;
}

describe("AccountCreatePage", () => {
  beforeEach(() => resetNavigation());

  it("starts on the name of a bank account with a zero balance from today", async () => {
    renderPage(<AccountCreatePage />);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveFocus());
    expect(screen.getByRole("heading", { level: 1, name: "Nova conta" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Conta bancária" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Caixa" })).toHaveAccessibleDescription(
      "Dinheiro guardado na própria companhia.",
    );
    expect(screen.getByRole("textbox", { name: "Saldo inicial" })).toHaveValue("0,00");
    expect(screen.getByRole("textbox", { name: "Data do saldo inicial" })).toHaveValue(
      formatCalendarDate(todayInBrasilia()),
    );
    expect(screen.getByRole("textbox", { name: "Código do banco" })).toHaveAttribute("placeholder", "001");
    expect(
      screen.getByText("O saldo que a conta tinha na data acima. Os lançamentos contam a partir dela."),
    ).toBeInTheDocument();
  });

  it("asks for the name and the bank details before sending", async () => {
    const bodies = capture("post");
    renderPage(<AccountCreatePage />);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));
    expect(await screen.findByText("Informe o nome da conta.")).toBeInTheDocument();
    expect(screen.getByText("Informe o código do banco.")).toBeInTheDocument();
    expect(screen.getByText("Informe a agência.")).toBeInTheDocument();
    expect(screen.getByText("Informe o número da conta.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveFocus();
    expect(bodies).toEqual([]);
  });

  it("registers a bank account and goes back to the list", async () => {
    const bodies = capture("post");
    const success = vi.spyOn(notify, "success");
    renderPage(<AccountCreatePage />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Sicredi Principal");
    await userEvent.type(screen.getByRole("textbox", { name: "Código do banco" }), "748");
    await userEvent.type(screen.getByRole("textbox", { name: "Agência" }), "0101");
    await userEvent.type(screen.getByRole("textbox", { name: "Número da conta" }), "12345-6");
    const balance = screen.getByRole("textbox", { name: "Saldo inicial" });
    await userEvent.clear(balance);
    await userEvent.type(balance, "12000000");
    const date = screen.getByRole("textbox", { name: "Data do saldo inicial" });
    await userEvent.clear(date);
    await userEvent.type(date, "01102026");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/contas"));
    expect(bodies).toEqual([
      {
        name: "Sicredi Principal",
        kind: "bank",
        bank: { bank_code: "748", branch: "0101", number: "12345-6" },
        opening_balance: 12_000_000,
        opening_on: "2026-10-01",
      },
    ]);
    expect(success).toHaveBeenCalledWith("Conta cadastrada.");
  });

  it("registers a caixa without bank details and with a negative balance", async () => {
    const bodies = capture("post");
    renderPage(<AccountCreatePage />);
    await userEvent.type(screen.getByRole("textbox", { name: "Código do banco" }), "748");
    await userEvent.click(screen.getByRole("radio", { name: "Caixa" }));
    expect(screen.queryByRole("textbox", { name: "Código do banco" })).not.toBeInTheDocument();
    expect(screen.getByText("Campos da conta bancária ocultos")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Conta bancária" }));
    expect(screen.getByRole("textbox", { name: "Código do banco" })).toHaveValue("");
    expect(screen.getByText("Campos da conta bancária mostrados")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Caixa" }));

    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Caixa da balança");
    const balance = screen.getByRole("textbox", { name: "Saldo inicial" });
    expect(balance).toHaveAccessibleDescription(
      "Saldo negativo O saldo que a conta tinha na data acima. Os lançamentos contam a partir dela.",
    );
    await userEvent.clear(balance);
    await userEvent.type(balance, "48000");
    await userEvent.click(screen.getByRole("checkbox", { name: "Saldo negativo" }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      name: "Caixa da balança",
      kind: "cash",
      opening_balance: -48_000,
      opening_on: todayInBrasilia(),
    });
  });

  it("offers Cartão after Caixa in the keyboard order, with its name and description", async () => {
    renderPage(<AccountCreatePage />);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveFocus());
    expect(screen.getAllByRole("radio")).toHaveLength(3);
    const names = ["Conta bancária", "Caixa", "Cartão"].map((name) => screen.getByRole("radio", { name }));
    expect(names[2]).toHaveAccessibleDescription("Cartão de crédito da companhia. As compras deixam o saldo negativo até a fatura ser paga.");
    await userEvent.click(names[0]);
    await userEvent.keyboard("{ArrowDown}");
    expect(names[1]).toHaveFocus();
    await userEvent.keyboard("{ArrowDown}");
    expect(names[2]).toHaveFocus();
    expect(names[2]).toBeChecked();
  });

  it("registers a card without bank details and with a negative opening balance", async () => {
    const bodies = capture("post");
    renderPage(<AccountCreatePage />);
    await userEvent.type(screen.getByRole("textbox", { name: "Código do banco" }), "748");
    await userEvent.click(screen.getByRole("radio", { name: "Cartão" }));
    expect(screen.queryByRole("textbox", { name: "Código do banco" })).not.toBeInTheDocument();
    expect(screen.getByText("Campos da conta bancária ocultos")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Cartão Corporativo");
    const balance = screen.getByRole("textbox", { name: "Saldo inicial" });
    expect(balance).toHaveAccessibleDescription(/Para um cartão, informe o valor da fatura em aberto/);
    await userEvent.clear(balance);
    await userEvent.type(balance, "35000");
    await userEvent.click(screen.getByRole("checkbox", { name: "Saldo negativo" }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      name: "Cartão Corporativo",
      kind: "card",
      opening_balance: -35_000,
      opening_on: todayInBrasilia(),
    });
  });

  it("shows a 422 on bank for a card in the alert at the top, not under a field", async () => {
    server.use(
      http.post("/accounts", ({ response }) =>
        response(422).json(errorBody("invalid", "Cartão não tem banco, agência e número.", "bank")),
      ),
    );
    renderPage(<AccountCreatePage />);
    await userEvent.click(screen.getByRole("radio", { name: "Cartão" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Cartão Corporativo");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Cartão não tem banco, agência e número.");
    expect(screen.getByRole("textbox", { name: "Nome" })).not.toHaveAccessibleDescription(/Cartão não tem banco/);
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows the type of a card without bank fields when editing", async () => {
    serveAccounts([aCard()]);
    server.use(
      http.get("/accounts/{id}", ({ response }) => response(200).json({ data: anAccountDetail(aCard()) })),
    );
    renderPage(<AccountEditPage id={aCard().id} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Cartão Corporativo" })).toBeInTheDocument();
    expect(screen.getByText("Cartão")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Agência" })).not.toBeInTheDocument();
  });

  it("puts a name already in use under Nome", async () => {
    server.use(
      http.post("/accounts", ({ response }) =>
        response(409).json(
          errorBody("account_name_in_use", "Já existe uma conta ou um cartão com este nome nesta companhia."),
        ),
      ),
    );
    renderPage(<AccountCreatePage />);
    await userEvent.click(screen.getByRole("radio", { name: "Caixa" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Caixa");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));
    const name = screen.getByRole("textbox", { name: "Nome" });
    await waitFor(() =>
      expect(name).toHaveAccessibleDescription("Já existe uma conta ou um cartão com este nome nesta companhia."),
    );
    await waitFor(() => expect(name).toHaveFocus());
    expect(router.push).not.toHaveBeenCalled();
  });

  it("closes the page to a member without account:create", () => {
    renderPage(<AccountCreatePage />, { membership: restrictedTo("account:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});

describe("AccountEditPage", () => {
  beforeEach(() => resetNavigation());

  it("locks the type and, for a member who is not the owner, the opening after the first lançamento (AC-27)", async () => {
    serveAccounts([anAccount()]);
    const bodies = capture("patch");
    const success = vi.spyOn(notify, "success");
    renderPage(<AccountEditPage id={ACCOUNT_ID} />, { membership: restrictedTo("account:read", "account:update") });

    expect(await screen.findByRole("heading", { level: 1, name: "Sicredi Principal" })).toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Saldo inicial" })).not.toBeInTheDocument();
    expect(screen.getByText("Conta bancária")).toBeInTheDocument();
    expect(screen.getByText("R$ 100.000,00")).toBeInTheDocument();
    expect(screen.getByText("01/10/2026")).toBeInTheDocument();
    expect(screen.getByText("Depois do primeiro lançamento, só o dono da companhia pode corrigir o saldo inicial e a data.")).toBeInTheDocument();

    const branch = screen.getByRole("textbox", { name: "Agência" });
    await userEvent.clear(branch);
    await userEvent.type(branch, "0202");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/contas"));
    expect(bodies).toEqual([{ bank: { bank_code: "748", branch: "0202", number: "12345-6" } }]);
    expect(success).toHaveBeenCalledWith("Alterações salvas.");
  });

  it("lets the opening change before the first lançamento", async () => {
    serveAccounts([aCashBox()]);
    const bodies = capture("patch");
    renderPage(<AccountEditPage id={aCashBox().id} />);
    const balance = await screen.findByRole("textbox", { name: "Saldo inicial" });
    expect(screen.queryByRole("textbox", { name: "Código do banco" })).not.toBeInTheDocument();
    await userEvent.clear(balance);
    await userEvent.type(balance, "500000");
    await userEvent.click(screen.getByRole("checkbox", { name: "Saldo negativo" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ opening_balance: -500_000 }]));
  });

  it("sends nothing when nothing changed and still confirms", async () => {
    serveAccounts([anAccount()]);
    const bodies = capture("patch");
    const success = vi.spyOn(notify, "success");
    renderPage(<AccountEditPage id={ACCOUNT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([]);
  });

  it("explains that the account got a lançamento meanwhile and reloads it", async () => {
    let fresh = false;
    server.use(
      http.get("/accounts/{id}", ({ response }) =>
        response(200).json({ data: anAccountDetail(aCashBox({ has_transactions: fresh })) }),
      ),
      http.patch("/accounts/{id}", ({ response }) => {
        fresh = true;
        return response(422).json(
          errorBody(
            "account_has_transactions",
            "O tipo, o saldo inicial e a data de abertura não podem mudar depois do primeiro lançamento.",
          ),
        );
      }),
    );
    renderPage(<AccountEditPage id={aCashBox().id} />, { membership: restrictedTo("account:read", "account:update") });
    const balance = await screen.findByRole("textbox", { name: "Saldo inicial" });
    await userEvent.clear(balance);
    await userEvent.type(balance, "1");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "O tipo, o saldo inicial e a data de abertura não podem mudar depois do primeiro lançamento.",
    );
    await waitFor(() => expect(alert).toHaveFocus());
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    expect(await screen.findByText("Depois do primeiro lançamento, só o dono da companhia pode corrigir o saldo inicial e a data.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Saldo inicial" })).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows the values without inputs to a member who may only read", async () => {
    serveAccounts([anAccount()]);
    renderPage(<AccountEditPage id={ACCOUNT_ID} />, { membership: restrictedTo("account:read") });
    expect(
      await screen.findByText("Você pode ver estes dados, mas não pode alterá-los."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.getByText("748")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover conta" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    expect(router.push).toHaveBeenCalledWith("/financeiro/contas");
  });

  it("shows the not-found state for an account that is gone", async () => {
    serveAccounts([]);
    renderPage(<AccountEditPage id="missing" />);
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para contas e caixa" })).toHaveAttribute(
      "href",
      "/financeiro/contas",
    );
  });

  it("removes the account from its page", async () => {
    serveAccounts([aCashBox({ balance: 0 })]);
    server.use(http.delete("/accounts/{id}", ({ response }) => response(200).json({ data: aCashBox() })));
    const success = vi.spyOn(notify, "success");
    renderPage(<AccountEditPage id={aCashBox().id} />);
    await userEvent.click(await screen.findByRole("button", { name: "Remover conta" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a conta Caixa da balança?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/contas"));
    expect(success).toHaveBeenCalledWith("Conta removida.");
  });
});
