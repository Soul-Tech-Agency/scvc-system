import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aHarvest, errorBody } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { VersionedTransaction } from "../api/correction-contract";
import {
  ACCOUNT_ID,
  CASH_ID,
  CONTRACT_ID,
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
  const description = await screen.findByRole("textbox", { name: "Descrição" });
  await screen.findByText("Sicredi PJ");
  return description;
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

  it("corrects the description and the category of a saída, and only shows the account, the value and the date", async () => {
    setup();
    const served = serveTransactionUpdate((id, body) => ({ ...tx(), ...body, id, version: 1 }) as VersionedTransaction);
    const success = vi.spyOn(notify, "success");
    renderPage(<TransactionEditPage id={TX_ID} />, { searchParams: "?voltar=%2Ffinanceiro%2Flancamentos%3Fconta%3Dx" });
    const description = await ready();
    expect(description).toHaveFocus();
    expect(screen.getByText("Saída")).toBeInTheDocument();
    expect(
      screen.getByText("Conta, valor, data e tipo não mudam. Para corrigir, estorne o lançamento e lance de novo."),
    ).toBeInTheDocument();
    expect(screen.getByText("10/10/2026")).toBeInTheDocument();
    expect(screen.getByText(/850,00/)).toBeInTheDocument();
    for (const name of ["Valor", "Data"]) expect(screen.queryByRole("textbox", { name })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Conta" })).not.toBeInTheDocument();

    await retype("Descrição", "Conserto do secador");
    await choose("Categoria", "Manutenção");
    await save();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/lancamentos?conta=x"));
    expect(served.ids).toEqual([TX_ID]);
    expect(served.bodies).toEqual([
      {
        version: 0,
        description: "Conserto do secador",
        category_id: MAINTENANCE_ID,
      },
    ]);
    expect(success).toHaveBeenCalledWith("Lançamento corrigido.");
  });

  it("goes back to the account's extrato when it did not come from the extrato", async () => {
    setup();
    serveTransactionUpdate((id, body) => ({ ...tx(), ...body, id, version: 1 }) as VersionedTransaction);
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await retype("Descrição", "Outra");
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

  it("shows the API's refusal of a money change in an Alert", async () => {
    setup(() => tx({ direction: "in", category_id: INCOME_ID, category_name: "Outras receitas" }));
    serveTransactionUpdate(() => ({ status: 422, code: "transaction_edit_ended", message: CONTRACT_MESSAGES.editEnded }));
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    expect(screen.getByText("Entrada")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mais detalhes (opcional)" })).not.toBeInTheDocument();
    await retype("Descrição", "Outra");
    await save();
    expect(await screen.findByRole("alert")).toHaveTextContent(CONTRACT_MESSAGES.editEnded);
  });

  it("AC-4: puts the API's category mismatch under Categoria", async () => {
    setup();
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    serveTransactionUpdate(() => ({ status: 422, code: "category_kind_mismatch", message: "A categoria é de outro tipo." }));
    await retype("Descrição", "Outra");
    await save();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveAccessibleDescription("A categoria é de outro tipo."),
    );
  });

  it("shows the category of an advance's lançamento as text, and still corrects the description", async () => {
    const entry = {
      ...tx({ category_name: "Compra de grão" }),
      contract_advance: { contract_id: CONTRACT_ID, linked: false },
    };
    setup(() => entry);
    const served = serveTransactionUpdate((id, body) => ({ ...tx(), ...body, id, version: 1 }) as VersionedTransaction);
    renderPage(<TransactionEditPage id={TX_ID} />, {
      membership: restrictedTo("transaction:read", "transaction:update", "account:read", "contract:read"),
    });
    await ready();
    expect(screen.getByText("Compra de grão")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Categoria" })).not.toBeInTheDocument();
    expect(
      screen.getByText("Este lançamento é de um adiantamento. Estorne o adiantamento no contrato."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o contrato" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${CONTRACT_ID}`,
    );
    await retype("Descrição", "Sinal da safra");
    await save();
    await waitFor(() => expect(served.bodies).toEqual([{ version: 0, description: "Sinal da safra" }]));
  });

  it("puts the API's refusal of an advance's category under Categoria", async () => {
    const message = "Este lançamento é de um adiantamento. Estorne o adiantamento no contrato.";
    setup();
    serveTransactionUpdate(() => ({ status: 422, code: "transaction_of_contract_advance", message }));
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await choose("Categoria", "Manutenção");
    await save();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveAccessibleDescription(message),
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

  it("AC-5: corrects the description of a transfer from its In side, always shown origin → destination", async () => {
    setup(() => transferIn);
    const served = serveTransactionUpdate((id) => ({ ...transferIn, id, version: 1 }));
    const success = vi.spyOn(notify, "success");
    renderPage(<TransactionEditPage id={IN_SIDE_ID} />);
    await ready();
    expect(screen.getByText("Transferência entre contas")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Contas, valor e data não mudam. Para corrigir, estorne a transferência e lance de novo. A descrição muda nos dois lados.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("Caixa")).toBeInTheDocument();
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();

    await retype("Descrição", "Retirada");
    await save();

    await waitFor(() => expect(served.bodies).toHaveLength(1));
    expect(served.ids).toEqual([IN_SIDE_ID]);
    expect(served.bodies[0]).toEqual({
      version: 0,
      description: "Retirada",
    });
    expect(success).toHaveBeenCalledWith("Transferência corrigida.");
  });

  it("AC-5: the history link is the transfer's", async () => {
    setup(() => transferIn);
    renderPage(<TransactionEditPage id={IN_SIDE_ID} />);
    await ready();
    expect(screen.getByRole("link", { name: "Ver histórico" })).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?entidade=transfer&registro=${TRANSFER_ID}`,
    );
  });

  it("AC-6: a baixa's lançamento opens no form and points to the conta", async () => {
    setup(() =>
      tx({ origin: "settlement", origin_id: "01960000-0000-7000-8000-0000000001b1", title_id: "01960000-0000-7000-8000-0000000001a1" }),
    );
    renderPage(<TransactionEditPage id={TX_ID} />);
    expect(await screen.findByText("Este lançamento é de uma baixa: estorne a baixa e registre outra.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a conta" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar/01960000-0000-7000-8000-0000000001a1",
    );
    expect(screen.queryByRole("textbox", { name: "Descrição" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    expect(router.push).toHaveBeenCalledWith("/financeiro/lancamentos");
  });

  it("AC-6: sends who can't reverse the baixa and register another to who can", async () => {
    setup(() => tx({ origin: "settlement", title_id: "01960000-0000-7000-8000-0000000001a1" }));
    renderPage(<TransactionEditPage id={TX_ID} />, {
      membership: restrictedTo("transaction:read", "transaction:update", "title:read", "settlement:delete"),
    });
    expect(
      await screen.findByText("Este lançamento é de uma baixa: peça a quem pode estornar a baixa e registrar outra."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a conta" })).toBeInTheDocument();
  });

  it("AC-6: the API's transaction_from_settlement on save swaps the form for the same notice", async () => {
    setup();
    serveTransactionUpdate(() => ({ status: 422, code: "transaction_from_settlement", message: CONTRACT_MESSAGES.fromSettlement }));
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await retype("Descrição", "Outra");
    await save();
    expect(await screen.findByText("Este lançamento é de uma baixa: estorne a baixa e registre outra.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Descrição" })).not.toBeInTheDocument();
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
    await retype("Descrição", "Outra");
    await save();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "Este lançamento foi alterado por outra pessoa. Atualize e tente de novo. Ao atualizar, o que você digitou é trocado pelo que está salvo.",
    );
    await waitFor(() => expect(alert).toHaveFocus());

    saved = tx({ amount: 90_000, version: 1 });
    const served = serveTransactionUpdate(() => saved);
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    expect(await screen.findByText(/900,00/)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("Conta de energia"));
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
    await retype("Descrição", "Outra");
    await save();
    const alert = await screen.findByRole("alert");
    server.use(
      mswHttp.get(`${API_URL}/transactions/:id`, () => HttpResponse.json(errorBody("internal", "Erro interno."), { status: 500 })),
    );
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(said).toHaveBeenCalledWith("Erro interno."));
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("Outra");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("a transfer's conflict names the transfer", async () => {
    setup(() => transferIn);
    serveTransactionUpdate(() => ({ status: 409, code: "conflict", message: CONTRACT_MESSAGES.conflict }));
    renderPage(<TransactionEditPage id={IN_SIDE_ID} />);
    await ready();
    await retype("Descrição", "Outra");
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
    await retype("Descrição", "Outra");
    await save();
    await waitFor(() => expect(info).toHaveBeenCalledWith("Este lançamento não existe mais."));
    expect(router.push).toHaveBeenCalledWith("/financeiro/lancamentos");
  });

  it("a category removed meanwhile: 404 on save keeps the form with the API's message", async () => {
    setup();
    serveTransactionUpdate(() => ({ status: 404, code: "not_found", message: "Categoria não encontrada." }));
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await choose("Categoria", "Manutenção");
    await save();
    expect(await screen.findByRole("alert")).toHaveTextContent("Categoria não encontrada.");
    expect(screen.getByRole("textbox", { name: "Descrição" })).toBeInTheDocument();
  });

  it("shows a 403 in an Alert", async () => {
    setup();
    serveTransactionUpdate(() => ({ status: 403, code: "forbidden", message: CONTRACT_MESSAGES.forbidden }));
    renderPage(<TransactionEditPage id={TX_ID} />);
    await ready();
    await retype("Descrição", "Outra");
    await save();
    expect(await screen.findByRole("alert")).toHaveTextContent(CONTRACT_MESSAGES.forbidden);
  });

  it("needs no account:read: the account is only shown", async () => {
    setup();
    const served = serveTransactionUpdate(() => tx());
    renderPage(<TransactionEditPage id={TX_ID} />, {
      membership: restrictedTo("transaction:update", "transaction:delete", "transaction:create", "category:read"),
    });
    await ready();
    expect(
      screen.getByText(
        "Conta, valor, data e tipo não mudam. Para corrigir, peça a quem pode estornar e lançar de novo.",
      ),
    ).toBeInTheDocument();
    await retype("Descrição", "Energia de outubro");
    await save();
    await waitFor(() => expect(served.bodies).toEqual([{ version: 0, description: "Energia de outubro" }]));
  });

  it("AC-9: without transaction:update the page is forbidden; create and delete alone do not open it", async () => {
    setup();
    renderPage(<TransactionEditPage id={TX_ID} />, {
      membership: restrictedTo("transaction:create", "transaction:delete", "account:read", "category:read"),
    });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });
});
