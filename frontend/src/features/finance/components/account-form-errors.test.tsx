import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { ACCOUNT_ID, aCashBox, anAccount, anAccountDetail } from "../test/factories";
import { renderPage, serveAccounts } from "../test/helpers";
import { AccountCreatePage, AccountEditPage } from "./account-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const NETWORK = "Sem conexão com o servidor. Confira a internet e tente de novo.";
const INTERNAL = "Erro interno. Tente novamente.";

async function fillBank() {
  await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Sicredi Principal");
  await userEvent.type(screen.getByRole("textbox", { name: "Código do banco" }), "748");
  await userEvent.type(screen.getByRole("textbox", { name: "Agência" }), "0101");
  await userEvent.type(screen.getByRole("textbox", { name: "Número da conta" }), "12345-6");
}

describe("AccountCreatePage: API failures", () => {
  beforeEach(() => resetNavigation());

  it("shows a network failure in a toast and keeps what was typed", async () => {
    server.use(http.post("/accounts", () => HttpResponse.error()));
    const error = vi.spyOn(notify, "error");
    renderPage(<AccountCreatePage />);
    await fillBank();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Sicredi Principal");
    expect(screen.getByRole("textbox", { name: "Agência" })).toHaveValue("0101");
    expect(screen.getByRole("button", { name: "Cadastrar conta" })).toBeEnabled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows a 500 in a toast and keeps the form", async () => {
    server.use(http.post("/accounts", ({ response }) => response(500).json(errorBody("internal", INTERNAL))));
    const error = vi.spyOn(notify, "error");
    renderPage(<AccountCreatePage />);
    await fillBank();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith(INTERNAL));
    expect(screen.getByRole("textbox", { name: "Número da conta" })).toHaveValue("12345-6");
  });

  it("shows the generic 409 conflict in a toast, not under the name", async () => {
    server.use(
      http.post("/accounts", ({ response }) =>
        response(409).json(errorBody("conflict", "Dois cadastros ao mesmo tempo. Tente de novo.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<AccountCreatePage />);
    await fillBank();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Dois cadastros ao mesmo tempo. Tente de novo."));
    expect(screen.getByRole("textbox", { name: "Nome" })).not.toHaveAttribute("aria-invalid");
  });

  it("puts a 422 on a bank field under that field", async () => {
    server.use(
      http.post("/accounts", ({ response }) =>
        response(422).json(errorBody("invalid", "A agência tem caracteres inválidos.", "bank.branch")),
      ),
    );
    renderPage(<AccountCreatePage />);
    await fillBank();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));

    const branch = screen.getByRole("textbox", { name: "Agência" });
    await waitFor(() => expect(branch).toHaveAccessibleDescription("A agência tem caracteres inválidos."));
    await waitFor(() => expect(branch).toHaveFocus());
  });

  it("puts a 422 on the whole bank under the bank code", async () => {
    server.use(
      http.post("/accounts", ({ response }) =>
        response(422).json(errorBody("invalid", "Informe os dados do banco.", "bank")),
      ),
    );
    renderPage(<AccountCreatePage />);
    await fillBank();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Código do banco" })).toHaveAccessibleDescription(
        "Informe os dados do banco.",
      ),
    );
  });

  it("puts a 422 on the opening date under the date", async () => {
    server.use(
      http.post("/accounts", ({ response }) =>
        response(422).json(errorBody("invalid", "A data não pode ser no futuro.", "opening_on")),
      ),
    );
    renderPage(<AccountCreatePage />);
    await fillBank();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Data do saldo inicial" })).toHaveAccessibleDescription(
        /A data não pode ser no futuro\./,
      ),
    );
  });

  it("puts a closed month of the company under the opening date, with the focus on it", async () => {
    const message = "O mês 09/2026 está fechado no financeiro. Escolha uma data de um mês aberto.";
    server.use(
      http.post("/accounts", ({ response }) =>
        response.untyped(
          Response.json({ error: { code: "period_closed", message, scope: "month", month: "2026-09" } }, { status: 422 }),
        ),
      ),
    );
    renderPage(<AccountCreatePage />);
    await fillBank();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));

    const date = screen.getByRole("textbox", { name: "Data do saldo inicial" });
    await waitFor(() =>
      expect(date).toHaveAccessibleDescription(
        /O mês 09\/2026 está fechado no financeiro\. Escolha uma data de um mês aberto\./,
      ),
    );
    await waitFor(() => expect(date).toHaveFocus());
  });

  it("puts a 422 on a field the form does not have in an Alert at the top", async () => {
    server.use(
      http.post("/accounts", ({ response }) =>
        response(422).json(errorBody("invalid", "O campo extra não é aceito.", "extra")),
      ),
    );
    renderPage(<AccountCreatePage />);
    await fillBank();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("O campo extra não é aceito.");
  });

  it("refuses an opening balance too large to keep exact", async () => {
    renderPage(<AccountCreatePage />);
    await fillBank();
    const balance = screen.getByRole("textbox", { name: "Saldo inicial" });
    await userEvent.clear(balance);
    await userEvent.click(balance);
    await userEvent.paste("99999999999999999");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));

    expect(await screen.findByText("Informe um valor de até R$ 100.000.000.000,00.")).toBeInTheDocument();
  });

  it("asks for the opening balance when it is cleared and for the date when it is empty", async () => {
    renderPage(<AccountCreatePage />);
    await fillBank();
    await userEvent.clear(screen.getByRole("textbox", { name: "Saldo inicial" }));
    await userEvent.clear(screen.getByRole("textbox", { name: "Data do saldo inicial" }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar conta" }));

    expect(
      await screen.findByText("Informe o saldo inicial. Use R$ 0,00 se a conta começa zerada."),
    ).toBeInTheDocument();
    expect(screen.getByText("Informe a data do saldo inicial.")).toBeInTheDocument();
  });

  it("asks before throwing away what was typed", async () => {
    renderPage(<AccountCreatePage />);
    await fillBank();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Descartar" }));
    expect(router.push).toHaveBeenCalledWith("/financeiro/contas");
  });

  it("leaves at once when nothing was typed", async () => {
    renderPage(<AccountCreatePage />);
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(router.push).toHaveBeenCalledWith("/financeiro/contas");
  });

  it("limits the texts to the API's 200 characters", () => {
    renderPage(<AccountCreatePage />);
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveAttribute("maxlength", "200");
    expect(screen.getByRole("textbox", { name: "Agência" })).toHaveAttribute("maxlength", "200");
    expect(screen.getByRole("textbox", { name: "Número da conta" })).toHaveAttribute("maxlength", "200");
  });
});

describe("AccountEditPage: the saved values", () => {
  beforeEach(() => resetNavigation());

  it("shows a saved negative balance as a positive value with the box checked", async () => {
    serveAccounts([aCashBox({ opening_balance: -480_000, has_transactions: false, balance: -480_000 })]);
    renderPage(<AccountEditPage id={aCashBox().id} />);

    const balance = await screen.findByRole("textbox", { name: "Saldo inicial" });
    expect(balance).toHaveValue("4.800,00");
    expect(screen.getByRole("checkbox", { name: "Saldo negativo" })).toBeChecked();
    expect(screen.queryByRole("textbox", { name: "Código do banco" })).not.toBeInTheDocument();
  });

  it("shows the type as text and the title as the account's name", async () => {
    serveAccounts([anAccount({ has_transactions: false })]);
    renderPage(<AccountEditPage id={ACCOUNT_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Sicredi Principal" })).toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    expect(screen.getByText("Conta bancária")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover conta" })).toBeInTheDocument();
  });

  it("shows a network failure on saving in a toast and keeps the new name", async () => {
    serveAccounts([anAccount({ has_transactions: true })]);
    server.use(http.patch("/accounts/{id}", () => HttpResponse.error()));
    const error = vi.spyOn(notify, "error");
    renderPage(<AccountEditPage id={ACCOUNT_ID} />);

    const name = await screen.findByRole("textbox", { name: "Nome" });
    await userEvent.type(name, " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(name).toHaveValue("Sicredi Principal 2");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("puts a name in use under Nome when saving a rename", async () => {
    serveAccounts([anAccount({ has_transactions: true })]);
    server.use(
      http.patch("/accounts/{id}", ({ response }) =>
        response(409).json(
          errorBody("account_name_in_use", "Já existe uma conta ou um cartão com este nome nesta companhia."),
        ),
      ),
    );
    renderPage(<AccountEditPage id={ACCOUNT_ID} />);

    const name = await screen.findByRole("textbox", { name: "Nome" });
    await userEvent.type(name, " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() =>
      expect(name).toHaveAccessibleDescription("Já existe uma conta ou um cartão com este nome nesta companhia."),
    );
    await waitFor(() => expect(name).toHaveFocus());
  });

  it("shows a 403 while loading as the forbidden state", async () => {
    server.use(
      http.get("/accounts/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<AccountEditPage id={ACCOUNT_ID} />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows the API's message with a retry when loading fails", async () => {
    let calls = 0;
    server.use(
      http.get("/accounts/{id}", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(500).json(errorBody("internal", INTERNAL))
          : response(200).json({ data: anAccountDetail() });
      }),
    );
    renderPage(<AccountEditPage id={ACCOUNT_ID} />);

    expect(await screen.findByText(INTERNAL)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Sicredi Principal" })).toBeInTheDocument();
  });
});
