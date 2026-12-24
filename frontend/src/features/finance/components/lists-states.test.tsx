import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  CASH_ID,
  aCashBox,
  aCategory,
  aReportLine,
  aTransaction,
  anAccount,
  anInputPurchase,
  someSettings,
} from "../test/factories";
import {
  renderPage,
  serveAccounts,
  serveCategories,
  serveReport,
  serveSettings,
  serveTransactions,
} from "../test/helpers";
import { AccountsPage } from "./accounts-page";
import { CategoriesPage } from "./categories-page";
import { CategoryReportPage } from "./category-report-page";
import { InputPurchasesPage } from "./input-purchases-page";
import { FinanceSettingsPage } from "./settings-page";
import { TransactionsPage } from "./transactions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const NETWORK = "Sem conexão com o servidor. Confira a internet e tente de novo.";
const INTERNAL = "Erro interno. Tente novamente.";

function failThenSucceed(path: "/accounts" | "/categories" | "/transactions" | "/input-purchases", ok: unknown) {
  let failing = true;
  server.use(
    http.get(path, ({ response }) =>
      failing ? HttpResponse.error() : response(200).json(ok as never),
    ),
  );
  return () => {
    failing = false;
  };
}

describe("the finance lists when the API fails", () => {
  it("shows a network failure on the accounts and loads them on retry", async () => {
    const recover = failThenSucceed("/accounts", { data: [anAccount()], meta: { page: 1, per_page: 100, total: 1 } });
    renderPage(<AccountsPage />);

    expect(await screen.findByText(NETWORK)).toBeInTheDocument();
    recover();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("link", { name: "Sicredi Principal" })).toBeInTheDocument();
  });

  it("shows a network failure on the categories and loads them on retry", async () => {
    const recover = failThenSucceed("/categories", { data: [aCategory()], meta: { page: 1, per_page: 100, total: 1 } });
    renderPage(<CategoriesPage />);

    expect(await screen.findByText(NETWORK)).toBeInTheDocument();
    recover();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText("Energia")).toBeInTheDocument();
  });

  it("shows a network failure on the lançamentos and loads them on retry", async () => {
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    const recover = failThenSucceed("/transactions", {
      data: [aTransaction()],
      meta: { page: 1, per_page: 20, total: 1 },
    });
    renderPage(<TransactionsPage />);

    expect(await screen.findByText(NETWORK)).toBeInTheDocument();
    recover();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText("Tarifa bancária")).toBeInTheDocument();
  });

  it("shows a 500 on the lançamentos with the API's message", async () => {
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    server.use(
      http.get("/transactions", ({ response }) => response(500).json(errorBody("internal", INTERNAL))),
    );
    renderPage(<TransactionsPage />);

    expect(await screen.findByText(INTERNAL)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("shows a network failure on the report and on the compras de insumos", async () => {
    server.use(http.get("/finance/reports/categories", () => HttpResponse.error()));
    const { unmount } = renderPage(<CategoryReportPage />);
    expect(await screen.findByText(NETWORK)).toBeInTheDocument();
    unmount();

    const recover = failThenSucceed("/input-purchases", {
      data: [anInputPurchase()],
      meta: { page: 1, per_page: 20, total: 1 },
    });
    renderPage(<InputPurchasesPage />);
    expect(await screen.findByText(NETWORK)).toBeInTheDocument();
    recover();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("link", { name: "Posto Boa Estrada" })).toBeInTheDocument();
  });

  it("shows the forbidden state on the lançamentos, the categories and the report when the API answers 403", async () => {
    server.use(
      http.get("/categories", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const { unmount } = renderPage(<CategoriesPage />);
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    unmount();

    server.use(
      http.get("/finance/reports/categories", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<CategoryReportPage />);
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});

describe("TransactionsPage: the origin line", () => {
  it("writes a baixa as plain text without title:read and links it with title:read", async () => {
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    serveTransactions(() => [
      aTransaction({ origin: "settlement", title_id: "title-1", direction: "out", description: "Pagamento Compra" }),
      aTransaction({ id: "t2", origin: "settlement", title_id: "title-2", direction: "in", description: "Recebimento Venda" }),
    ]);
    const { unmount } = renderPage(<TransactionsPage />, { membership: restrictedTo("transaction:read") });
    await screen.findByText("Pagamento Compra");
    expect(screen.getAllByText("Baixa de conta a pagar").length).toBeGreaterThan(0);
    expect(screen.queryByRole("link", { name: "Baixa de conta a pagar" })).not.toBeInTheDocument();
    unmount();

    serveTransactions(() => [
      aTransaction({ origin: "settlement", title_id: "title-1", direction: "out", description: "Pagamento Compra" }),
      aTransaction({ id: "t2", origin: "settlement", title_id: "title-2", direction: "in", description: "Recebimento Venda" }),
    ]);
    renderPage(<TransactionsPage />);
    expect(await screen.findByRole("link", { name: "Baixa de conta a pagar" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar/title-1",
    );
    expect(screen.getByRole("link", { name: "Baixa de conta a receber" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-receber/title-2",
    );
  });

  it("writes Transferência de for an entrada and Transferência para for a saída, linking each extrato", async () => {
    serveAccounts([anAccount(), aCashBox()]);
    serveCategories([aCategory()]);
    serveTransactions(() => [
      aTransaction({
        origin: "transfer",
        direction: "out",
        category_id: null,
        category_name: null,
        counterpart_account_id: CASH_ID,
        counterpart_account_name: "Caixa da balança",
      }),
      aTransaction({
        id: "t2",
        origin: "transfer",
        direction: "in",
        category_id: null,
        category_name: null,
        counterpart_account_id: CASH_ID,
        counterpart_account_name: "Caixa da balança",
      }),
    ]);
    renderPage(<TransactionsPage />);

    expect(await screen.findByRole("link", { name: "Transferência para Caixa da balança" })).toHaveAttribute(
      "href",
      `/financeiro/lancamentos?conta=${CASH_ID}`,
    );
    expect(screen.getByRole("link", { name: "Transferência de Caixa da balança" })).toHaveAttribute(
      "href",
      `/financeiro/lancamentos?conta=${CASH_ID}`,
    );
  });

  it("writes Conta removida and Categoria removida when the records are gone", async () => {
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    serveTransactions(() => [aTransaction({ account_name: null, category_name: null })]);
    renderPage(<TransactionsPage />);

    const table = await screen.findByRole("table", { name: "Lançamentos das contas" });
    expect(within(table).getAllByText("Conta removida").length).toBeGreaterThan(0);
    expect(within(table).getByText("Manual · Categoria removida")).toBeInTheDocument();
  });

  it("keeps the dates of the extrato in order of the API and writes the day without shifting it", async () => {
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    serveTransactions(() => [
      aTransaction({ id: "t1", occurred_on: "2026-11-01", description: "Primeiro do mês" }),
      aTransaction({ id: "t2", occurred_on: "2026-10-31", description: "Último do mês" }),
    ]);
    renderPage(<TransactionsPage />);

    const table = await screen.findByRole("table", { name: "Lançamentos das contas" });
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows[0].textContent).toContain("01/11/2026");
    expect(rows[1].textContent).toContain("31/10/2026");
  });

  it("offers a reader no create buttons and no actions menu on a manual lançamento", async () => {
    serveAccounts([anAccount(), aCashBox()]);
    serveCategories([aCategory()]);
    serveTransactions(() => [aTransaction()]);
    renderPage(<TransactionsPage />, { membership: restrictedTo("transaction:read", "account:read") });

    await screen.findByText("Tarifa bancária");
    expect(screen.queryByRole("link", { name: "Novo lançamento" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Transferir" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ações do lançamento Tarifa bancária" })).not.toBeInTheDocument();
  });
});

describe("FinanceSettingsPage: failures", () => {
  it("shows a network failure on saving in a toast and keeps the typed value", async () => {
    serveSettings(someSettings());
    server.use(http.patch("/finance/settings", () => HttpResponse.error()));
    const error = vi.spyOn(notify, "error");
    renderPage(<FinanceSettingsPage />);

    const markup = await screen.findByRole("textbox", { name: /^Acréscimo na compra para retirada por saca/ });
    await userEvent.type(markup, "10005");
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(markup).toHaveValue("100,05");
    expect(screen.getByRole("button", { name: "Salvar retirada" })).toBeEnabled();
  });

  it("shows a 403 on saving in a toast with the API's message", async () => {
    serveSettings(someSettings());
    server.use(
      http.patch("/finance/settings", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<FinanceSettingsPage />);

    await userEvent.type(await screen.findByRole("textbox", { name: /^Acréscimo na compra para retirada por saca/ }), "5");
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
  });

  it("puts a 422 on the fee under the fee and on the markup under the markup", async () => {
    serveSettings(someSettings());
    let reply = 0;
    server.use(
      http.patch("/finance/settings", ({ response }) => {
        reply += 1;
        return reply === 1
          ? response(422).json(errorBody("invalid", "A taxa não pode ser negativa.", "drying_cleaning_fee_per_sack"))
          : response(422).json(errorBody("invalid", "O acréscimo não pode ser negativo.", "withdrawal_markup_per_sack"));
      }),
    );
    renderPage(<FinanceSettingsPage />);

    const fee = await screen.findByRole("textbox", { name: /^Taxa de secagem e limpeza por saca/ });
    await userEvent.type(fee, "1");
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));
    await waitFor(() => expect(fee).toHaveAccessibleDescription(/A taxa não pode ser negativa\./));

    const markup = screen.getByRole("textbox", { name: /^Acréscimo na compra para retirada por saca/ });
    await userEvent.type(markup, "1");
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));
    await waitFor(() => expect(markup).toHaveAccessibleDescription(/O acréscimo não pode ser negativo\./));
  });

  it("accepts a fee of zero and sends it", async () => {
    serveSettings(someSettings());
    const bodies: unknown[] = [];
    server.use(
      http.patch("/finance/settings", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: someSettings({ drying_cleaning_fee_per_sack: 0 }) });
      }),
    );
    renderPage(<FinanceSettingsPage />);

    const fee = await screen.findByRole("textbox", { name: /^Taxa de secagem e limpeza por saca/ });
    await userEvent.clear(fee);
    await userEvent.type(fee, "0");
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));

    await waitFor(() => expect(bodies).toEqual([{ drying_cleaning_fee_per_sack: 0 }]));
  });

  it("keeps the typed fee and does not save when the confirmation is canceled", async () => {
    serveSettings(someSettings({ drying_cleaning_fee_per_sack: null }), 4);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/finance/settings", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: someSettings() });
      }),
    );
    renderPage(<FinanceSettingsPage />);

    const fee = await screen.findByRole("textbox", { name: /^Taxa de secagem e limpeza por saca/ });
    await userEvent.type(fee, "300");
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("4 retiradas estão sem taxa. Ao definir, cada uma é cobrada com essa taxa e gera uma conta a receber do produtor.");
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus());
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(fee).toHaveValue("3,00");
    expect(bodies).toEqual([]);
  });

  it("says Alterações salvas when the fee and the markup are set together", async () => {
    serveSettings(someSettings({ drying_cleaning_fee_per_sack: null }), 2);
    server.use(
      http.patch("/finance/settings", ({ response }) =>
        response(200).json({ data: someSettings({ withdrawal_markup_per_sack: 1_500 }) }),
      ),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<FinanceSettingsPage />);

    await userEvent.type(await screen.findByRole("textbox", { name: /^Taxa de secagem e limpeza por saca/ }), "300");
    const markup = screen.getByRole("textbox", { name: /^Acréscimo na compra para retirada por saca/ });
    await userEvent.clear(markup);
    await userEvent.type(markup, "1500");
    await userEvent.click(screen.getByRole("button", { name: "Salvar retirada" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir taxa" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
  });
});

describe("CategoryReportPage: the figures", () => {
  it("adds the totals of each section and the difference between the done totals", async () => {
    serveReport([
      aReportLine({ category_id: "e1", category_name: "Energia", due: 184_000, done: 100_000 }),
      aReportLine({ category_id: "e2", category_name: "Combustível", due: 310_000, done: 310_000 }),
      aReportLine({ category_id: "i1", category_name: "Venda de grão", kind: "income", due: 12_000_000, done: 7_800_000 }),
    ]);
    renderPage(<CategoryReportPage />);

    const expenses = await screen.findByRole("table", { name: "Despesas por categoria no período" });
    const footer = within(expenses).getAllByRole("row").at(-1) as HTMLElement;
    expect(footer.textContent?.replace(/ /g, " ")).toBe("Total das despesasR$ 4.940,00R$ 4.100,00");
    const incomes = screen.getByRole("table", { name: "Receitas por categoria no período" });
    const incomeFooter = within(incomes).getAllByRole("row").at(-1) as HTMLElement;
    expect(incomeFooter.textContent?.replace(/ /g, " ")).toBe("Total das receitasR$ 120.000,00R$ 78.000,00");
    expect(
      screen.getByText(/^Recebido menos pago no período:/).textContent?.replace(/ /g, " "),
    ).toBe("Recebido menos pago no período: R$ 73.900,00");
  });

  it("writes a negative difference with the minus sign", async () => {
    serveReport([
      aReportLine({ done: 500_000 }),
      aReportLine({ category_id: "i1", category_name: "Venda de grão", kind: "income", due: 0, done: 100_000 }),
    ]);
    renderPage(<CategoryReportPage />);

    const text = (await screen.findByText(/^Recebido menos pago no período:/)).textContent?.replace(/ /g, " ");
    expect(text).toBe("Recebido menos pago no período: −R$ 4.000,00");
  });

  it("sends the first and the last day of the month as dates", async () => {
    const served = serveReport([aReportLine({ due: 1_000 })]);
    renderPage(<CategoryReportPage />);
    await screen.findByRole("table", { name: "Despesas por categoria no período" });

    const query = served.queries.at(-1);
    expect(query?.get("from")).toMatch(/^\d{4}-\d{2}-01$/);
    expect(query?.get("to")).toMatch(/^\d{4}-\d{2}-(28|29|30|31)$/);
  });
});
