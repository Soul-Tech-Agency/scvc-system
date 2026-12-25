import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import {
  ACCOUNT_TOTALS,
  ACCOUNT_ID,
  CASH_ID,
  INCOME_ID,
  aCashBox,
  aCategory,
  aTransaction,
  anAccount,
} from "../test/factories";
import { renderPage, serveAccounts, serveCategories } from "../test/helpers";
import { TransactionFormPage } from "./transaction-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const NETWORK = "Sem conexão com o servidor. Confira a internet e tente de novo.";
const INTERNAL = "Erro interno. Tente novamente.";

const energy = aCategory();
const otherIncome = aCategory({ id: INCOME_ID, name: "Outras receitas", kind: "income" });

function setup(accounts = [anAccount(), aCashBox()]) {
  const reads = { accounts: 0, categories: 0 };
  const served = serveAccounts(accounts);
  serveCategories([energy, otherIncome]);
  server.use(
    http.get("/accounts", ({ request, response }) => {
      reads.accounts += 1;
      const query = new URL(request.url).searchParams;
      return response(200).json({
        data: accounts,
        meta: {
          page: 1,
          per_page: Number(query.get("per_page") ?? 20),
          total: accounts.length,
          totals: ACCOUNT_TOTALS,
        },
      });
    }),
    http.get("/categories", ({ request, response }) => {
      reads.categories += 1;
      const query = new URL(request.url).searchParams;
      const kind = query.get("kind");
      const data = [energy, otherIncome].filter((each) => (kind ? each.kind === kind : true));
      return response(200).json({ data, meta: { page: 1, per_page: 100, total: data.length } });
    }),
  );
  return { reads, served };
}

async function typeAmount(text: string) {
  await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), text);
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function fillOutflow() {
  await waitFor(() =>
    expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Sicredi Principal"),
  );
  await typeAmount("3800");
  await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Tarifa bancária");
  await choose("Categoria", "Energia");
}

function renderOutflow(search = `?tipo=saida&conta=${ACCOUNT_ID}`) {
  return renderPage(<TransactionFormPage />, { searchParams: search });
}

describe("TransactionFormPage: API failures", () => {
  beforeEach(() => resetNavigation());

  it("shows a network failure in a toast and keeps what was typed", async () => {
    setup();
    server.use(http.post("/transactions", () => HttpResponse.error()));
    const error = vi.spyOn(notify, "error");
    renderOutflow();
    await fillOutflow();
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("38,00");
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("Tarifa bancária");
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Energia");
    expect(screen.getByRole("button", { name: "Registrar saída" })).toBeEnabled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows a 500 in a toast and keeps the form usable", async () => {
    setup();
    server.use(
      http.post("/transactions", ({ response }) => response(500).json(errorBody("internal", INTERNAL))),
    );
    const error = vi.spyOn(notify, "error");
    renderOutflow();
    await fillOutflow();
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith(INTERNAL));
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("38,00");
    expect(screen.getByRole("button", { name: "Registrar saída" })).toBeEnabled();
  });

  it("shows a 409 conflict in a toast and fetches the pickers again", async () => {
    const { reads } = setup();
    server.use(
      http.post("/transactions", ({ response }) =>
        response(409).json(errorBody("conflict", "A categoria foi removida ao mesmo tempo. Tente de novo.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    renderOutflow();
    await fillOutflow();
    const before = { ...reads };
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("A categoria foi removida ao mesmo tempo. Tente de novo."),
    );
    await waitFor(() => expect(reads.accounts).toBeGreaterThan(before.accounts));
    await waitFor(() => expect(reads.categories).toBeGreaterThan(before.categories));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows a 403 in an Alert at the top with the API's message", async () => {
    setup();
    server.use(
      http.post("/transactions", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderOutflow();
    await fillOutflow();
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Você não tem permissão para esta ação.");
    await waitFor(() => expect(alert).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("38,00");
  });

  it("puts a 422 on an unknown field in an Alert at the top", async () => {
    setup();
    server.use(
      http.post("/transactions", ({ response }) =>
        response(422).json(errorBody("invalid", "Há um campo que a tela não conhece.", "other_field")),
      ),
    );
    renderOutflow();
    await fillOutflow();
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Há um campo que a tela não conhece.");
  });

  it("puts the 422 on the amount under Valor", async () => {
    setup();
    server.use(
      http.post("/transactions", ({ response }) =>
        response(422).json(errorBody("invalid", "O valor é grande demais para a conta.", "amount")),
      ),
    );
    renderOutflow();
    await fillOutflow();
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    const amount = screen.getByRole("textbox", { name: "Valor" });
    await waitFor(() =>
      expect(amount).toHaveAccessibleDescription(/O valor é grande demais para a conta\./),
    );
    await waitFor(() => expect(amount).toHaveFocus());
  });

  it("puts the 422 on the description under Descrição", async () => {
    setup();
    server.use(
      http.post("/transactions", ({ response }) =>
        response(422).json(errorBody("invalid", "A descrição tem caracteres inválidos.", "description")),
      ),
    );
    renderOutflow();
    await fillOutflow();
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveAccessibleDescription(
        "A descrição tem caracteres inválidos.",
      ),
    );
  });

  it("puts the API's refusal of the destination under Entra na conta", async () => {
    setup();
    server.use(
      http.post("/accounts/{id}/transfer", ({ response }) =>
        response(422).json(errorBody("invalid", "A conta de destino é igual à de origem.", "to_account_id")),
      ),
    );
    renderOutflow(`?tipo=transferencia&conta=${ACCOUNT_ID}`);
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Sai da conta" })).toHaveTextContent("Sicredi Principal"),
    );
    await choose("Entra na conta", "Caixa da balança");
    await typeAmount("1000");
    await userEvent.click(screen.getByRole("button", { name: "Transferir" }));

    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Entra na conta" })).toHaveAccessibleDescription(
        "A conta de destino é igual à de origem.",
      ),
    );
  });
});

describe("TransactionFormPage: the value and the date", () => {
  beforeEach(() => resetNavigation());

  it("asks for a value above zero when the amount is zero", async () => {
    setup();
    renderOutflow();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Sicredi Principal"),
    );
    await typeAmount("0");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    expect(await screen.findByText("Informe um valor maior que zero.")).toBeInTheDocument();
  });

  it("refuses a value too large to keep exact", async () => {
    setup();
    renderOutflow();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Sicredi Principal"),
    );
    await userEvent.click(screen.getByRole("textbox", { name: "Valor" }));
    await userEvent.paste("99999999999999999");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    expect(await screen.findByText("Informe um valor de até R$ 100.000.000.000,00.")).toBeInTheDocument();
  });

  it("asks for a valid date", async () => {
    setup();
    renderOutflow();
    await fillOutflow();
    const date = screen.getByRole("textbox", { name: "Data" });
    await userEvent.clear(date);
    await userEvent.type(date, "31022026");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    expect(await screen.findByText("Data inválida. Use dd/mm/aaaa.")).toBeInTheDocument();
  });

  it("asks for a date when it is empty", async () => {
    setup();
    renderOutflow();
    await fillOutflow();
    await userEvent.clear(screen.getByRole("textbox", { name: "Data" }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    expect(await screen.findByText("Informe a data.")).toBeInTheDocument();
  });

  it("goes to the month of a lançamento dated in another month", async () => {
    const bodies: unknown[] = [];
    setup();
    server.use(
      http.post("/transactions", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aTransaction() });
      }),
    );
    renderOutflow();
    await fillOutflow();
    const date = screen.getByRole("textbox", { name: "Data" });
    await userEvent.clear(date);
    await userEvent.type(date, "15032024");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() =>
      expect(router.push).toHaveBeenCalledWith(
        `/financeiro/lancamentos?conta=${ACCOUNT_ID}&periodo=personalizado&de=2024-03-01&ate=2024-03-31`,
      ),
    );
    expect(bodies).toMatchObject([{ occurred_on: "2024-03-15" }]);
  });

  it("warns that a transfer takes the origin below zero without blocking it", async () => {
    setup([aCashBox({ balance: 1_000 }), anAccount()]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/accounts/{id}/transfer", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({
          data: { transfer_id: "tr", outgoing: aTransaction(), incoming: aTransaction() },
        });
      }),
    );
    renderOutflow(`?tipo=transferencia&conta=${CASH_ID}`);
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Sai da conta" })).toHaveTextContent("Caixa da balança"),
    );
    await choose("Entra na conta", "Sicredi Principal");
    await typeAmount("5000");
    expect(screen.getByText("A conta ficará com saldo negativo.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Transferir" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
  });

  it("registers another transfer keeping both accounts and putting the description back", async () => {
    setup();
    const bodies: unknown[] = [];
    server.use(
      http.post("/accounts/{id}/transfer", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({
          data: { transfer_id: "tr", outgoing: aTransaction(), incoming: aTransaction() },
        });
      }),
    );
    renderOutflow(`?tipo=transferencia&conta=${ACCOUNT_ID}`);
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Sai da conta" })).toHaveTextContent("Sicredi Principal"),
    );
    await choose("Entra na conta", "Caixa da balança");
    await typeAmount("2500");
    const description = screen.getByRole("textbox", { name: "Descrição" });
    await userEvent.clear(description);
    await userEvent.type(description, "Reforço do caixa");
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outro" })[0]);

    await waitFor(() => expect(bodies).toHaveLength(1));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor" })).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("");
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("Transferência entre contas");
    expect(screen.getByRole("combobox", { name: "Sai da conta" })).toHaveTextContent("Sicredi Principal");
    expect(screen.getByRole("combobox", { name: "Entra na conta" })).toHaveTextContent("Caixa da balança");
    expect(screen.getByText("Transferência registrada. Formulário limpo.")).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });
});

describe("TransactionFormPage: leaving the form", () => {
  beforeEach(() => resetNavigation());

  it("asks before throwing away what was typed, and leaves when Descartar is chosen", async () => {
    setup();
    renderOutflow();
    await fillOutflow();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(dialog).toHaveTextContent("O que você digitou será perdido.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar editando" }));
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("38,00");

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Descartar" }),
    );
    expect(router.push).toHaveBeenCalledWith("/financeiro/lancamentos");
  });

  it("leaves at once when nothing was typed", async () => {
    setup();
    renderPage(<TransactionFormPage />, { searchParams: "?tipo=entrada" });
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar" }));

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(router.push).toHaveBeenCalledWith("/financeiro/lancamentos");
  });

  it("starts on the account when the company has more than one", async () => {
    setup();
    renderPage(<TransactionFormPage />, { searchParams: "?tipo=entrada" });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Conta" })).toHaveFocus());
  });
});
