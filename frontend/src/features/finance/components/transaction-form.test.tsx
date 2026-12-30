import { configure, screen, waitFor, within } from "@testing-library/react";
import baseUserEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { aHarvest, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  ACCOUNT_ID,
  CASH_ID,
  EXPENSE_ID,
  INCOME_ID,
  PLANTING_ID,
  aCard,
  aCashBox,
  aCategory,
  aPlanting,
  aTransaction,
  anAccount,
} from "../test/factories";
import { farmCompany, renderPage, serveAccounts, serveCategories, serveHarvests, servePlantings } from "../test/helpers";
import { TransactionFormPage } from "./transaction-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const userEvent = {
  click: (...args: Parameters<ReturnType<typeof baseUserEvent.setup>["click"]>) =>
    baseUserEvent.setup({ delay: null }).click(...args),
  type: (...args: Parameters<ReturnType<typeof baseUserEvent.setup>["type"]>) =>
    baseUserEvent.setup({ delay: null }).type(...args),
};

const energy = aCategory();
const otherIncome = aCategory({ id: INCOME_ID, name: "Outras receitas", kind: "income" });

function setup(accounts = [anAccount(), aCashBox()]) {
  serveAccounts(accounts);
  serveCategories([energy, otherIncome]);
  const bodies: unknown[] = [];
  server.use(
    http.post("/transactions", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ data: aTransaction() });
    }),
    http.post("/accounts/{id}/transfer", async ({ request, params, response }) => {
      bodies.push({ from: params.id, ...((await request.json()) as object) });
      return response(201).json({
        data: { transfer_id: "tr1", outgoing: aTransaction(), incoming: aTransaction() },
      });
    }),
  );
  return bodies;
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function typeAmount(text: string) {
  await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), text);
}

describe("TransactionFormPage", () => {
  beforeEach(() => resetNavigation());

  it("asks for the kind first and shows no field before it", async () => {
    setup();
    renderPage(<TransactionFormPage />);
    expect(screen.getByRole("heading", { level: 1, name: "Novo lançamento" })).toBeInTheDocument();
    expect(screen.getByText("Escolha o tipo de lançamento para continuar.")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Entrada" })).not.toBeChecked();
    expect(screen.getByRole("radio", { name: "Saída" })).not.toBeChecked();
    expect(screen.queryByRole("textbox", { name: "Valor" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Registrar/ })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("radio", { name: "Entrada" }));
    expect(screen.getByText("Dinheiro que entrou na conta: um depósito, por exemplo.")).toBeInTheDocument();
    expect(screen.getByText("Campos de entrada mostrados")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Entrada" })).toHaveFocus();
  });

  it("registers a saída in the account of the link and goes to its extrato", async () => {
    const bodies = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<TransactionFormPage />, { searchParams: `?tipo=saida&conta=${ACCOUNT_ID}` });

    const account = await screen.findByRole("combobox", { name: "Conta" });
    await waitFor(() => expect(account).toHaveTextContent("Sicredi Principal"));
    await waitFor(() => expect(account).toHaveFocus());
    expect(screen.getByText("O saldo inicial desta conta é de 01/10/2026.")).toBeInTheDocument();
    expect(screen.getByText(/Saldo da conta:/)).toHaveTextContent("Saldo da conta: R$ 120.000,00");
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveAccessibleDescription(
      /^Saldo da conta: R\$\s120\.000,00$/,
    );

    await typeAmount("3800");
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Tarifa bancária");
    await choose("Categoria", "Energia");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() =>
      expect(router.push).toHaveBeenCalledWith(`/financeiro/lancamentos?conta=${ACCOUNT_ID}`),
    );
    expect(bodies).toEqual([
      {
        account_id: ACCOUNT_ID,
        direction: "out",
        amount: 3_800,
        occurred_on: todayInBrasilia(),
        description: "Tarifa bancária",
        category_id: EXPENSE_ID,
      },
    ]);
    expect(success).toHaveBeenCalledWith("Saída registrada.");
  });

  it("keeps the person in the field being typed when the accounts arrive", async () => {
    setup([anAccount()]);
    const loaded = Promise.withResolvers<void>();
    server.use(http.get("/accounts", () => loaded.promise));
    renderPage(<TransactionFormPage />, { searchParams: `?tipo=saida&conta=${ACCOUNT_ID}` });

    const description = screen.getByRole("textbox", { name: "Descrição" });
    await userEvent.type(description, "Nota 12");
    loaded.resolve();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Sicredi Principal"),
    );
    expect(description).toHaveFocus();
    await baseUserEvent.keyboard("34");
    expect(description).toHaveValue("Nota 1234");
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("");
  });

  it("warns, without blocking, when a saída takes the account below zero", async () => {
    setup([aCashBox({ balance: 1_000 }), anAccount()]);
    renderPage(<TransactionFormPage />, { searchParams: `?tipo=saida&conta=${CASH_ID}` });
    await waitFor(() =>
      expect(screen.getByText(/Saldo da conta:/)).toHaveTextContent("Saldo da conta: R$ 10,00"),
    );
    await typeAmount("1001");
    expect(screen.getByText("A conta ficará com saldo negativo.")).toBeInTheDocument();
  });

  it("clears the category when the direction changes", async () => {
    setup();
    renderPage(<TransactionFormPage />, { searchParams: "?tipo=saida" });
    await choose("Categoria", "Energia");
    await userEvent.click(screen.getByRole("radio", { name: "Entrada" }));
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Escolha a categoria");
    expect(
      screen.getByText("Campos de entrada mostrados. Categoria limpa: ela é de outro tipo."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("combobox", { name: "Categoria" }));
    expect(await screen.findByRole("option", { name: /Outras receitas/ })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /Energia/ })).not.toBeInTheDocument();
  });

  it("transfers between two accounts with the prefilled description", async () => {
    const bodies = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<TransactionFormPage />, { searchParams: `?tipo=transferencia&conta=${ACCOUNT_ID}` });
    expect(await screen.findByRole("textbox", { name: "Descrição" })).toHaveValue("Transferência entre contas");
    expect(
      screen.getByText("Tira o dinheiro de uma conta e põe em outra. Os dois lados ficam registrados."),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Sai da conta" })).toHaveTextContent("Sicredi Principal"),
    );
    await userEvent.click(screen.getByRole("combobox", { name: "Entra na conta" }));
    expect(screen.queryByRole("option", { name: /^Sicredi Principal/ })).not.toBeInTheDocument();
    await userEvent.click(await screen.findByRole("option", { name: /^Caixa da balança/ }));
    await typeAmount("500000");
    await userEvent.click(screen.getByRole("button", { name: "Transferir" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      from: ACCOUNT_ID,
      to_account_id: CASH_ID,
      amount: 500_000,
      occurred_on: todayInBrasilia(),
      description: "Transferência entre contas",
    });
    expect(success).toHaveBeenCalledWith("Transferência registrada.");
  });

  it("picks the only account and disables the transfer beside a credit card", async () => {
    setup([anAccount(), aCard({ has_bills: true })]);
    renderPage(<TransactionFormPage />, { searchParams: "?tipo=entrada" });
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Sicredi Principal"),
    );
    expect(screen.getByRole("radio", { name: "Transferência entre contas" })).toBeDisabled();
  });

  it("disables the transfer and picks the only account when the company has one", async () => {
    setup([anAccount()]);
    renderPage(<TransactionFormPage />, { searchParams: "?tipo=entrada" });
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Sicredi Principal"),
    );
    expect(screen.getByRole("radio", { name: "Transferência entre contas" })).toBeDisabled();
    expect(screen.getByText("Cadastre outra conta para transferir.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar conta" })).toHaveAttribute(
      "href",
      "/financeiro/contas/nova",
    );
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor" })).toHaveFocus());
  });

  it("registers another, keeping the kind, the account, and the date", async () => {
    const bodies = setup();
    renderPage(<TransactionFormPage />, { searchParams: `?tipo=entrada&conta=${ACCOUNT_ID}` });
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Sicredi Principal"),
    );
    await typeAmount("230000");
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Depósito");
    await choose("Categoria", "Outras receitas");
    const buttons = screen.getAllByRole("button", { name: "Registrar e adicionar outro" });
    await userEvent.click(buttons[buttons.length - 1]);

    await waitFor(() => expect(bodies).toHaveLength(1));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor" })).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("");
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("");
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Escolha a categoria");
    expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Sicredi Principal");
    expect(screen.getByRole("radio", { name: "Entrada" })).toBeChecked();
    expect(screen.getByText("Entrada registrada. Formulário limpo.")).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("asks for each field with the spec's words", async () => {
    setup();
    renderPage(<TransactionFormPage />, { searchParams: "?tipo=entrada" });
    await userEvent.click(await screen.findByRole("button", { name: "Registrar entrada" }));
    expect(await screen.findByText("Escolha a conta.")).toBeInTheDocument();
    expect(screen.getByText("Informe o valor.")).toBeInTheDocument();
    expect(screen.getByText("Informe a descrição.")).toBeInTheDocument();
    expect(screen.getByText("Escolha a categoria.")).toBeInTheDocument();
  });

  it("puts the API's date refusal under Data and a category mismatch under Categoria", async () => {
    setup();
    let reply = 0;
    server.use(
      http.post("/transactions", ({ response }) => {
        reply += 1;
        return reply === 1
          ? response(422).json(
              errorBody("invalid", "A data não pode ser antes da abertura da conta (01/10/2026).", "occurred_on"),
            )
          : response(422).json(
              errorBody(
                "category_kind_mismatch",
                "Use uma categoria de despesa para saídas e contas a pagar, e uma de receita para entradas e contas a receber.",
              ),
            );
      }),
    );
    renderPage(<TransactionFormPage />, { searchParams: `?tipo=saida&conta=${ACCOUNT_ID}` });
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Sicredi Principal"),
    );
    await typeAmount("100");
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Tarifa");
    await choose("Categoria", "Energia");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    const date = screen.getByRole("textbox", { name: "Data" });
    await waitFor(() =>
      expect(date).toHaveAccessibleDescription("A data não pode ser antes da abertura da conta (01/10/2026)."),
    );
    await waitFor(() => expect(date).toHaveFocus());

    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveAccessibleDescription(
        "Use uma categoria de despesa para saídas e contas a pagar, e uma de receita para entradas e contas a receber.",
      ),
    );
  });

  it("shows a removed account or category in an Alert at the top", async () => {
    setup();
    server.use(
      http.post("/transactions", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<TransactionFormPage />, { searchParams: `?tipo=saida&conta=${ACCOUNT_ID}` });
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Sicredi Principal"),
    );
    await typeAmount("100");
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Tarifa");
    await choose("Categoria", "Energia");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Registro não encontrado.");
    await waitFor(() => expect(alert).toHaveFocus());
  });

  it("keeps the button disabled when a required picker cannot be read", async () => {
    serveAccounts([anAccount(), aCashBox()]);
    renderPage(<TransactionFormPage />, {
      searchParams: "?tipo=entrada",
      membership: restrictedTo("transaction:create", "account:read"),
    });
    expect(
      await screen.findAllByText("Você não tem permissão para ver as categorias."),
    ).toHaveLength(2);
    expect(screen.getByRole("button", { name: "Registrar entrada" })).toBeDisabled();
    await userEvent.click(screen.getByRole("radio", { name: "Transferência entre contas" }));
    expect(screen.queryByText("Você não tem permissão para ver as categorias.")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Transferir" })).toBeEnabled();
  });

  it("registers a category from the picker and chooses it", async () => {
    setup();
    server.use(
      http.post("/categories", async ({ request, response }) => {
        const body = (await request.json()) as { name: string; kind: string };
        return response(201).json({
          data: aCategory({ id: "c-new", name: body.name, kind: body.kind }),
        });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<TransactionFormPage />, { searchParams: "?tipo=saida" });
    await userEvent.click(await screen.findByRole("combobox", { name: "Categoria" }));
    await userEvent.click(await screen.findByRole("option", { name: "Cadastrar categoria" }));
    const dialog = await screen.findByRole("dialog", { name: "Nova categoria" });
    expect(within(dialog).getByRole("radio", { name: "Despesa" })).toBeChecked();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Nome" }), "Fretes de insumos");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cadastrar categoria" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Categoria cadastrada."));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Fretes de insumos");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveFocus());
    expect(screen.queryByText("Informe o valor.")).not.toBeInTheDocument();
  });

  it("closes the page without transaction:create", () => {
    renderPage(<TransactionFormPage />, { membership: restrictedTo("transaction:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});

describe("the field Talhão of a saída", () => {
  beforeEach(() => resetNavigation());

  const talhao = "Talhão (opcional)";
  const more = "Mais detalhes (opcional)";

  function farmSetup() {
    const bodies = setup();
    serveHarvests([aHarvest()]);
    const plantings = servePlantings([aPlanting()]);
    return { bodies, plantings };
  }

  async function fillSaida() {
    const account = await screen.findByRole("combobox", { name: "Conta" });
    await waitFor(() => expect(account).toHaveTextContent("Sicredi Principal"));
    await typeAmount("3800");
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Colheita terceirizada");
    await choose("Categoria", "Energia");
  }

  it("is only on a saída of a farm with field:read", async () => {
    farmSetup();
    const merchant = renderPage(<TransactionFormPage />, { searchParams: `?tipo=saida&conta=${ACCOUNT_ID}` });
    await screen.findByRole("combobox", { name: "Conta" });
    expect(screen.queryByRole("button", { name: more })).not.toBeInTheDocument();
    merchant.unmount();

    const entrada = renderPage(<TransactionFormPage />, {
      company: farmCompany,
      searchParams: `?tipo=entrada&conta=${ACCOUNT_ID}`,
    });
    await screen.findByRole("combobox", { name: "Conta" });
    expect(screen.queryByRole("button", { name: more })).not.toBeInTheDocument();
    entrada.unmount();

    renderPage(<TransactionFormPage />, {
      company: farmCompany,
      membership: restrictedTo("transaction:create", "account:read", "category:read", "harvest:read"),
      searchParams: `?tipo=saida&conta=${ACCOUNT_ID}`,
    });
    await screen.findByRole("combobox", { name: "Conta" });
    expect(screen.queryByRole("button", { name: more })).not.toBeInTheDocument();
  });

  it("sends the chosen plantio, chosen inside the closed details", async () => {
    const { bodies } = farmSetup();
    renderPage(<TransactionFormPage />, { company: farmCompany, searchParams: `?tipo=saida&conta=${ACCOUNT_ID}` });
    await fillSaida();
    expect(screen.queryByRole("combobox", { name: talhao })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: more }));
    await choose("Safra", "Soja 2025/26");
    await choose(talhao, "Talhão A");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ direction: "out", planting_id: PLANTING_ID });
  });

  it("warns with no number and no list when the member may not read the purchases", async () => {
    farmSetup();
    server.use(
      http.get("/input-purchases/alike", ({ response }) => response(200).json({ data: { total: 1, purchases: [] } })),
    );
    renderPage(<TransactionFormPage />, { company: farmCompany, searchParams: `?tipo=saida&conta=${ACCOUNT_ID}` });
    await fillSaida();
    await userEvent.click(screen.getByRole("button", { name: more }));
    await choose("Safra", "Soja 2025/26");
    await choose(talhao, "Talhão A");

    expect(await screen.findByText(/Nos últimos 120 dias há compra de insumo do mesmo/)).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "Compras de insumos parecidas" })).not.toBeInTheDocument();
  });

  it("sends no plantio when none is chosen", async () => {
    const { bodies } = farmSetup();
    renderPage(<TransactionFormPage />, { company: farmCompany, searchParams: `?tipo=saida&conta=${ACCOUNT_ID}` });
    await fillSaida();
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("planting_id");
  });

  it("opens the details for a 422 on planting_id and refreshes the talhões on a 404", async () => {
    const { plantings } = farmSetup();
    let status = 422;
    server.use(
      http.post("/transactions", ({ response }) =>
        status === 422
          ? response(422).json(
              errorBody("invalid", "Só contas a pagar e saídas lançadas à mão podem ser de um talhão.", "planting_id"),
            )
          : response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<TransactionFormPage />, { company: farmCompany, searchParams: `?tipo=saida&conta=${ACCOUNT_ID}` });
    await fillSaida();
    await userEvent.click(screen.getByRole("button", { name: more }));
    await choose("Safra", "Soja 2025/26");
    await choose(talhao, "Talhão A");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    expect(
      await screen.findByText("Só contas a pagar e saídas lançadas à mão podem ser de um talhão."),
    ).toBeInTheDocument();

    status = 404;
    const before = plantings.queries.length;
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Registro não encontrado.");
    await waitFor(() => expect(plantings.queries.length).toBeGreaterThan(before));
  });
});
