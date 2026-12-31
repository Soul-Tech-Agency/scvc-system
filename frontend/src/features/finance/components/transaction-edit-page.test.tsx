import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aHarvest, errorBody } from "@/test/factories";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { VersionedTransaction } from "../api/correction-contract";
import {
  ACCOUNT_ID,
  CASH_ID,
  EXPENSE_ID,
  INCOME_ID,
  PLANTING_ID,
  aCashBox,
  aCategory,
  aPlanting,
  aTransaction,
  anAccount,
} from "../test/factories";
import { CONTRACT_MESSAGES, serveTransaction, serveTransactionUpdate } from "../test/correction";
import { farmCompany, renderPage, serveAccounts, serveCategories, serveHarvests, servePlantings } from "../test/helpers";
import { TransactionEditPage, safeBack } from "./transaction-edit-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 5_000 });

const TX_ID = "01960000-0000-7000-8000-0000000000d1";
const IN_SIDE_ID = "01960000-0000-7000-8000-0000000000d6";
const BB_ID = "01960000-0000-7000-8000-0000000000f3";
const MAINTENANCE_ID = "01960000-0000-7000-8000-0000000000e3";
const TRANSFER_ID = "01960000-0000-7000-8000-0000000000c9";

const sicredi = anAccount({ name: "Sicredi PJ", opening_on: "2026-01-01" });
const caixa = aCashBox({ name: "Caixa", opening_on: "2026-01-01" });
const bb = anAccount({ id: BB_ID, name: "Banco do Brasil PF", opening_on: "2026-02-01" });

const energy = aCategory({ name: "Energia" });
const maintenance = aCategory({ id: MAINTENANCE_ID, name: "Manutenção" });
const income = aCategory({ id: INCOME_ID, name: "Outras receitas", kind: "income" });

function tx(overrides: Partial<VersionedTransaction> = {}): VersionedTransaction {
  return {
    ...aTransaction({
      id: TX_ID,
      account_id: ACCOUNT_ID,
      account_name: "Sicredi PJ",
      direction: "out",
      amount: 85_000,
      occurred_on: "2026-10-10",
      description: "Conta de energia",
      category_id: EXPENSE_ID,
      category_name: "Energia",
    }),
    version: 0,
    ...overrides,
  };
}

const transferIn = tx({
  id: IN_SIDE_ID,
  account_id: CASH_ID,
  account_name: "Caixa",
  direction: "in",
  amount: 500_000,
  description: "Transferência entre contas",
  origin: "transfer",
  origin_id: TRANSFER_ID,
  category_id: null,
  category_name: null,
  counterpart_account_id: ACCOUNT_ID,
  counterpart_account_name: "Sicredi PJ",
});

function setup(read: () => VersionedTransaction = () => tx()) {
  serveAccounts([sicredi, caixa, bb]);
  serveCategories([energy, maintenance, income]);
  serveTransaction(() => read());
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function retype(name: string, text: string) {
  const field = screen.getByRole("textbox", { name });
  await userEvent.clear(field);
  await userEvent.type(field, text);
}

async function ready() {
  const amount = await screen.findByRole("textbox", { name: "Valor" });
  await waitFor(() => expect(screen.getByRole("combobox", { name: /Conta|Sai da conta/ })).toHaveTextContent(/Sicredi PJ/));
  return amount;
}

function save() {
  return userEvent.click(screen.getByRole("button", { name: "Salvar" }));
}

describe("safeBack", () => {
  it("accepts only the lançamentos list and paths under it", () => {
    expect(safeBack("/financeiro/lancamentos")).toBe("/financeiro/lancamentos");
    expect(safeBack("/financeiro/lancamentos?conta=x")).toBe("/financeiro/lancamentos?conta=x");
    expect(safeBack("/financeiro/lancamentos/abc/editar")).toBe("/financeiro/lancamentos/abc/editar");
    expect(safeBack("/financeiro/lancamentos-x")).toBeNull();
    expect(safeBack("/financeiro/lancamentosx?conta=1")).toBeNull();
    expect(safeBack("/financeiro/lancamentos//evil.example")).toBeNull();
    expect(safeBack("https://evil.example/financeiro/lancamentos")).toBeNull();
    expect(safeBack("//evil.example")).toBeNull();
    expect(safeBack(null)).toBeNull();
  });
});

describe("Editar lançamento (finance-entry-correction S1)", () => {
  beforeEach(() => resetNavigation());

  it("AC-1: corrects every field of a manual saída in place, sending only what changed with its version", async () => {
    setup();
    const served = serveTransactionUpdate((id, body) => ({ ...tx(), ...body, id, version: 1 }) as VersionedTransaction);
    const success = vi.spyOn(notify, "success");
    renderPage(<TransactionEditPage id={TX_ID} />, { searchParams: "?voltar=%2Ffinanceiro%2Flancamentos%3Fconta%3Dx" });
    const amount = await ready();
    expect(amount).toHaveFocus();
    expect(screen.getByText("Saída")).toBeInTheDocument();
    expect(screen.getByText("Para trocar saída por entrada, remova o lançamento e lance de novo.")).toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Data" })).toHaveAccessibleDescription(
      "O saldo inicial desta conta é de 01/01/2026.",
    );

    await choose("Conta", "Caixa");
    await retype("Valor", "58000");
    await retype("Data", "12/10/2026");
    await retype("Descrição", "Conserto do secador");
    await choose("Categoria", "Manutenção");
    await save();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/lancamentos?conta=x"));
    expect(served.ids).toEqual([TX_ID]);
    expect(served.bodies).toEqual([
      {
        version: 0,
        account_id: CASH_ID,
        amount: 58_000,
        occurred_on: "2026-10-12",
        description: "Conserto do secador",
        category_id: MAINTENANCE_ID,
      },
    ]);
    expect(success).toHaveBeenCalledWith("Lançamento corrigido.");
  });

  it("goes back to the new account's extrato in the new date's month when it did not come from the extrato", async () => {
    setup();
    serveTransactionUpdate((id, body) => ({ ...tx(), ...body, id, version: 1 }) as VersionedTransaction);
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await retype("Valor", "58000");
    await save();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(expect.stringMatching(/^\/financeiro\/lancamentos\?conta=/)));
  });

  it("says there is nothing to save and makes no call when nothing changed", async () => {
    setup();
    const served = serveTransactionUpdate(() => tx());
    const info = vi.spyOn(notify, "info");
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await save();
    await waitFor(() => expect(info).toHaveBeenCalledWith("Nenhuma alteração para salvar."));
    expect(served.bodies).toEqual([]);
    expect(router.push).toHaveBeenCalled();
  });

  it("AC-3: an entrada is locked as Entrada and the API's direction refusal goes to an Alert", async () => {
    setup(() => tx({ direction: "in", category_id: INCOME_ID, category_name: "Outras receitas" }));
    serveTransactionUpdate(() => ({ status: 422, code: "invalid", field: "direction", message: CONTRACT_MESSAGES.direction }));
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    expect(screen.getByText("Entrada")).toBeInTheDocument();
    expect(screen.getByText("Para trocar entrada por saída, remova o lançamento e lance de novo.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mais detalhes (opcional)" })).not.toBeInTheDocument();
    await retype("Valor", "1000");
    await save();
    expect(await screen.findByRole("alert")).toHaveTextContent(CONTRACT_MESSAGES.direction);
  });

  it("AC-4: puts the API's opening-date refusal under Data and a category mismatch under Categoria", async () => {
    setup();
    serveTransactionUpdate(() => ({
      status: 422,
      code: "invalid",
      field: "occurred_on",
      message: "A data não pode ser antes da abertura da conta (01/02/2026).",
    }));
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await retype("Data", "01/01/2026");
    await save();
    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Data" })).toHaveAccessibleDescription(
        "A data não pode ser antes da abertura da conta (01/02/2026).",
      ),
    );

    serveTransactionUpdate(() => ({ status: 422, code: "category_kind_mismatch", message: "A categoria é de outro tipo." }));
    await retype("Descrição", "Outra");
    await save();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveAccessibleDescription("A categoria é de outro tipo."),
    );
  });

  it("AC-2: clears the plantio of a saída, sending null", async () => {
    setup(() => tx({ planting_id: PLANTING_ID, planting_name: "Talhão A · Soja 2025/26" }));
    serveHarvests([aHarvest()]);
    servePlantings([aPlanting()]);
    const served = serveTransactionUpdate(() => tx());
    renderPage(<TransactionEditPage id={TX_ID} />, { company: farmCompany });
    await ready();
    const talhao = await screen.findByRole("combobox", { name: "Talhão (opcional)" });
    await waitFor(() => expect(talhao).toHaveTextContent("Talhão A"));
    await userEvent.click(screen.getByRole("button", { name: "Limpar talhão" }));
    await save();
    await waitFor(() => expect(served.bodies).toEqual([{ version: 0, planting_id: null }]));
  });

  it("AC-2: a member without field:read keeps the plantio linked and never sends it", async () => {
    setup(() => tx({ planting_id: PLANTING_ID, planting_name: "Talhão A · Soja 2025/26" }));
    const served = serveTransactionUpdate(() => tx());
    renderPage(<TransactionEditPage id={TX_ID} />, {
      company: farmCompany,
      membership: restrictedTo("transaction:update", "account:read", "category:read"),
    });
    await ready();
    expect(screen.getByText("Esta saída está ligada a um talhão. Ela continua ligada.")).toBeInTheDocument();
    await retype("Descrição", "Energia de outubro");
    await save();
    await waitFor(() => expect(served.bodies).toEqual([{ version: 0, description: "Energia de outubro" }]));
  });

  it("AC-5: corrects a transfer from its In side, always shown origin → destination", async () => {
    setup(() => transferIn);
    const served = serveTransactionUpdate((id) => ({ ...transferIn, id, version: 1 }));
    const success = vi.spyOn(notify, "success");
    renderPage(<TransactionEditPage id={IN_SIDE_ID} />);
    await ready();
    expect(screen.getByText("Transferência entre contas")).toBeInTheDocument();
    expect(screen.getByText("Os dois lados mudam juntos.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Sai da conta" })).toHaveTextContent("Sicredi PJ");
    expect(screen.getByRole("combobox", { name: "Entra na conta" })).toHaveTextContent("Caixa");
    expect(screen.queryByRole("combobox", { name: "Categoria" })).not.toBeInTheDocument();

    await choose("Entra na conta", "Banco do Brasil PF");
    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Data" })).toHaveAccessibleDescription(
        "O saldo inicial desta conta é de 01/02/2026.",
      ),
    );
    await retype("Valor", "450000");
    await retype("Data", "11/10/2026");
    await retype("Descrição", "Retirada");
    await save();

    await waitFor(() => expect(served.bodies).toHaveLength(1));
    expect(served.ids).toEqual([IN_SIDE_ID]);
    expect(served.bodies[0]).toEqual({
      version: 0,
      amount: 450_000,
      occurred_on: "2026-10-11",
      description: "Retirada",
      to_account_id: BB_ID,
    });
    expect(success).toHaveBeenCalledWith("Transferência corrigida.");
  });

  it("AC-5: the API's same-account refusal goes under Entra na conta; the history link is the transfer's", async () => {
    setup(() => transferIn);
    serveTransactionUpdate(() => ({ status: 422, code: "invalid", field: "to_account_id", message: CONTRACT_MESSAGES.sameAccount }));
    renderPage(<TransactionEditPage id={IN_SIDE_ID} />);
    await ready();
    expect(screen.getByRole("link", { name: "Ver histórico" })).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?entidade=transfer&registro=${TRANSFER_ID}`,
    );
    await retype("Valor", "1000");
    await save();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Entra na conta" })).toHaveAccessibleDescription(CONTRACT_MESSAGES.sameAccount),
    );
  });

  it("AC-6: a baixa's lançamento opens no form and points to the conta", async () => {
    setup(() =>
      tx({ origin: "settlement", origin_id: "01960000-0000-7000-8000-0000000001b1", title_id: "01960000-0000-7000-8000-0000000001a1" }),
    );
    renderPage(<TransactionEditPage id={TX_ID} />);
    expect(await screen.findByText("Este lançamento é de uma baixa: corrija a baixa.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a conta" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar/01960000-0000-7000-8000-0000000001a1",
    );
    expect(screen.queryByRole("textbox", { name: "Valor" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    expect(router.push).toHaveBeenCalledWith("/financeiro/lancamentos");
  });

  it("AC-6: the API's transaction_from_settlement on save swaps the form for the same notice", async () => {
    setup();
    serveTransactionUpdate(() => ({ status: 422, code: "transaction_from_settlement", message: CONTRACT_MESSAGES.fromSettlement }));
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await retype("Valor", "1000");
    await save();
    expect(await screen.findByText("Este lançamento é de uma baixa: corrija a baixa.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Valor" })).not.toBeInTheDocument();
  });

  it("AC-7: a removed or unknown lançamento shows the not-found state", async () => {
    serveAccounts([sicredi]);
    serveTransaction(() => ({ status: 404, code: "not_found", message: "Lançamento não encontrado." }));
    renderPage(<TransactionEditPage id={TX_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Lançamento não encontrado" })).toBeInTheDocument();
    expect(screen.getByText("Ele pode ter sido removido.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ir para os lançamentos" })).toHaveAttribute("href", "/financeiro/lancamentos");
  });

  it("AC-8: a conflict shows the Alert with focus, and Atualizar refills the form with the saved values", async () => {
    let saved = tx();
    setup(() => saved);
    serveTransactionUpdate(() => ({ status: 409, code: "conflict", message: CONTRACT_MESSAGES.conflict }));
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await retype("Valor", "1000");
    await save();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "Este lançamento foi alterado por outra pessoa. Atualize e tente de novo. Ao atualizar, o que você digitou é trocado pelo que está salvo.",
    );
    await waitFor(() => expect(alert).toHaveFocus());

    saved = tx({ amount: 90_000, version: 1 });
    const served = serveTransactionUpdate(() => saved);
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("900,00"));
    await retype("Descrição", "Energia");
    await save();
    await waitFor(() => expect(served.bodies).toEqual([{ version: 1, description: "Energia" }]));
  });

  it("keeps the form and says the error when Atualizar fails", async () => {
    setup(() => tx());
    serveTransactionUpdate(() => ({ status: 409, code: "conflict", message: CONTRACT_MESSAGES.conflict }));
    const said = vi.spyOn(notify, "error");
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await retype("Valor", "1000");
    await save();
    const alert = await screen.findByRole("alert");
    server.use(
      mswHttp.get(`${API_URL}/transactions/:id`, () => HttpResponse.json(errorBody("internal", "Erro interno."), { status: 500 })),
    );
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(said).toHaveBeenCalledWith("Erro interno."));
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("10,00");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("selects the refilled value after a conflict, so what is typed replaces it", async () => {
    let saved = tx();
    setup(() => saved);
    serveTransactionUpdate(() => ({ status: 409, code: "conflict", message: CONTRACT_MESSAGES.conflict }));
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await retype("Valor", "1000");
    await save();
    const alert = await screen.findByRole("alert");
    saved = tx({ amount: 90_000, version: 1 });
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    const value = screen.getByRole("textbox", { name: "Valor" });
    await waitFor(() => expect(value).toHaveValue("900,00"));
    await userEvent.click(value);
    await userEvent.keyboard("5000");
    expect(value).toHaveValue("50,00");
  });

  it("a transfer's conflict names the transfer", async () => {
    setup(() => transferIn);
    serveTransactionUpdate(() => ({ status: 409, code: "conflict", message: CONTRACT_MESSAGES.conflict }));
    renderPage(<TransactionEditPage id={IN_SIDE_ID} />);
    await ready();
    await retype("Valor", "1000");
    await save();
    expect(await screen.findByRole("alert")).toHaveTextContent(/^Esta transferência foi alterada por outra pessoa/);
  });

  it("a lançamento removed meanwhile: 404 on save goes back with a toast", async () => {
    let gone = false;
    serveAccounts([sicredi, caixa, bb]);
    serveCategories([energy, maintenance, income]);
    serveTransaction(() => (gone ? { status: 404, code: "not_found", message: "Lançamento não encontrado." } : tx()));
    serveTransactionUpdate(() => {
      gone = true;
      return { status: 404, code: "not_found", message: "Lançamento não encontrado." };
    });
    const info = vi.spyOn(notify, "info");
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await retype("Valor", "1000");
    await save();
    await waitFor(() => expect(info).toHaveBeenCalledWith("Este lançamento não existe mais."));
    expect(router.push).toHaveBeenCalledWith("/financeiro/lancamentos");
  });

  it("an account removed meanwhile: 404 on save keeps the form with the API's message", async () => {
    setup();
    serveTransactionUpdate(() => ({ status: 404, code: "not_found", message: "Conta não encontrada." }));
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await choose("Conta", "Caixa");
    await save();
    expect(await screen.findByRole("alert")).toHaveTextContent("Conta não encontrada.");
    expect(screen.getByRole("textbox", { name: "Valor" })).toBeInTheDocument();
  });

  it("shows a 403 in an Alert", async () => {
    setup();
    serveTransactionUpdate(() => ({ status: 403, code: "forbidden", message: CONTRACT_MESSAGES.forbidden }));
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await retype("Valor", "1000");
    await save();
    expect(await screen.findByRole("alert")).toHaveTextContent(CONTRACT_MESSAGES.forbidden);
  });

  it("without account:read saves what does not change the account, without sending it", async () => {
    setup();
    const served = serveTransactionUpdate(() => tx());
    renderPage(<TransactionEditPage id={TX_ID} />, {
      membership: restrictedTo("transaction:update", "category:read"),
    });
    await screen.findByRole("textbox", { name: "Valor" });
    expect(screen.getAllByText("Você não tem permissão para ver as contas.").length).toBeGreaterThan(0);
    expect(screen.queryByRole("combobox", { name: "Conta" })).not.toBeInTheDocument();
    await retype("Descrição", "Energia de outubro");
    await retype("Data", "12/10/2026");
    expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled();
    await save();
    await waitFor(() =>
      expect(served.bodies).toEqual([{ version: 0, occurred_on: "2026-10-12", description: "Energia de outubro" }]),
    );
  });

  it("AC-9: without transaction:update the page is forbidden; create and delete alone do not open it", async () => {
    setup();
    renderPage(<TransactionEditPage id={TX_ID} />, {
      membership: restrictedTo("transaction:create", "transaction:delete", "account:read", "category:read"),
    });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  describe("Q-1 (a) / AC-34: a lançamento on a removed account", () => {
    const removed = tx();
    const message = "A conta Sicredi PJ foi removida. Para mudar o valor ou a conta, restaure a conta antes.";

    function serveRemovedSicredi() {
      server.use(
        http.get("/accounts/{id}", ({ params, response }) =>
          params.id === ACCOUNT_ID
            ? response(200).json({ data: { ...sicredi, deleted_at: "2026-10-20T12:00:00Z", first_transaction_on: null } })
            : response(200).json({ data: { ...caixa, first_transaction_on: null } }),
        ),
      );
    }

    function removedSetup() {
      serveAccounts([caixa, bb]);
      serveCategories([energy, maintenance, income]);
      serveTransaction(() => removed);
      serveRemovedSicredi();
    }

    it("keeps the person in the field being typed when the account is restored meanwhile", async () => {
      removedSetup();
      const { queryClient } = renderPage(<TransactionEditPage id={TX_ID} />);
      await waitFor(() => expect(screen.getByRole("textbox", { name: "Data" })).toHaveFocus());
      const description = screen.getByRole("textbox", { name: "Descrição" });
      await userEvent.type(description, " de");
      serveAccounts([sicredi, caixa, bb]);
      await act(() => queryClient.invalidateQueries());
      expect(await screen.findByRole("textbox", { name: "Valor" })).toBeInTheDocument();
      expect(description).toHaveFocus();
      await userEvent.keyboard(" outubro");
      expect(description).toHaveValue("Conta de energia de outubro");
    });

    it("locks the account and the value, explains why, and saves the other fields", async () => {
      removedSetup();
      const served = serveTransactionUpdate(() => removed);
      renderPage(<TransactionEditPage id={TX_ID} />);
      expect(
        await screen.findByText(
          "A conta Sicredi PJ foi removida. Você pode corrigir a data, a descrição, a categoria e o talhão. Para mudar o valor ou a conta, restaure a conta antes.",
        ),
      ).toBeInTheDocument();
      expect(screen.getByText("Sicredi PJ (removida)")).toBeInTheDocument();
      expect(screen.queryByRole("textbox", { name: "Valor" })).not.toBeInTheDocument();
      expect(screen.queryByRole("combobox", { name: "Conta" })).not.toBeInTheDocument();
      expect(screen.getByRole("textbox", { name: "Data" })).toHaveFocus();
      await retype("Descrição", "Energia de outubro");
      await choose("Categoria", "Manutenção");
      await save();
      await waitFor(() =>
        expect(served.bodies).toEqual([{ version: 0, description: "Energia de outubro", category_id: MAINTENANCE_ID }]),
      );
    });

    it("the API's 422 invalid on account_id turns the Alert destructive with Atualizar", async () => {
      removedSetup();
      serveTransactionUpdate(() => ({ status: 422, code: "invalid", field: "account_id", message }));
      renderPage(<TransactionEditPage id={TX_ID} />);
      await screen.findByText("Sicredi PJ (removida)");
      await retype("Descrição", "Energia de outubro");
      await save();
      const alert = await screen.findByRole("alert");
      expect(alert).toHaveTextContent(message);
      expect(within(alert).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    });

    it("a transfer with a removed side locks both accounts and names it", async () => {
      serveAccounts([caixa, bb]);
      serveTransaction(() => transferIn);
      serveRemovedSicredi();
      const served = serveTransactionUpdate(() => transferIn);
      renderPage(<TransactionEditPage id={IN_SIDE_ID} />);
      expect(
        await screen.findByText(
          "A conta Sicredi PJ foi removida. Você pode corrigir a data e a descrição. Para mudar o valor ou a conta, restaure a conta antes.",
        ),
      ).toBeInTheDocument();
      expect(screen.queryByRole("combobox", { name: "Sai da conta" })).not.toBeInTheDocument();
      expect(screen.queryByRole("combobox", { name: "Entra na conta" })).not.toBeInTheDocument();
      expect(screen.getByText("Sicredi PJ (removida)")).toBeInTheDocument();
      expect(screen.getByText("Caixa")).toBeInTheDocument();
      await retype("Descrição", "Retirada");
      await save();
      await waitFor(() => expect(served.bodies).toEqual([{ version: 0, description: "Retirada" }]));
    });
  });
});
