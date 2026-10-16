import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { aMovement, aMovementLine } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import {
  INPUT_PURCHASE_ID,
  aCashBox,
  aCategory,
  aFreight,
  aReportLine,
  aSettlement,
  aTitle,
  aTransaction,
  anAccount,
  anInputPurchase,
  anInputPurchaseItem,
  anInstallment,
  someSettings,
  TITLE_ID,
} from "../test/factories";
import {
  renderPage,
  serveAccounts,
  serveCategories,
  serveFreights,
  serveInputPurchase,
  serveMovements,
  serveReport,
  serveSettings,
  serveTitle,
  serveTitles,
  serveTransactions,
} from "../test/helpers";
import { AccountsPage } from "./accounts-page";
import { CategoryReportPage } from "./category-report-page";
import { FreightsPage } from "./freights-page";
import { InputPurchasePage } from "./input-purchase-page";
import { FinanceSettingsPage } from "./settings-page";
import { TitlePage } from "./title-page";
import { TitlesPage } from "./titles-page";
import { TransactionsPage } from "./transactions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const HUGE = 9_007_199_254_740_992;
const TOO_LARGE = "Valor muito grande";

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

describe("a value too large to show", () => {
  it("writes Valor muito grande for a balance and leaves the total of the accounts out", async () => {
    serveAccounts([anAccount({ balance: HUGE }), aCashBox({ balance: 1_000 })]);
    renderPage(<AccountsPage />);

    const table = await screen.findByRole("table", { name: "Lista de contas e caixa" });
    expect(within(table).getAllByText(TOO_LARGE).length).toBeGreaterThan(0);
    expect(within(table).getByText("R$ 10,00")).toBeInTheDocument();
    expect(screen.queryByText(/Saldo total R\$/)).not.toBeInTheDocument();
  });

  it("writes Valor muito grande for the amount of a lançamento in the list and in the balance column", async () => {
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    serveTransactions(() => [aTransaction({ amount: HUGE, balance_after: HUGE })]);
    renderPage(<TransactionsPage />);

    const table = await screen.findByRole("table", { name: "Lançamentos das contas" });
    expect(within(table).getAllByText(TOO_LARGE).length).toBeGreaterThan(0);
    expect(within(table).queryByText(/R\$\s9\.007/)).not.toBeInTheDocument();
  });

  it("writes Valor muito grande for the figures of a conta and its totals", async () => {
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    serveTitles(() => [aTitle({ amount: HUGE, open_amount: HUGE })], {
      totals: { open_amount: HUGE, overdue_amount: 0 },
    });
    renderPage(<TitlesPage kind="payable" />);

    const table = await screen.findByRole("table", { name: "Lista de contas a pagar" });
    expect(within(table).getAllByText(TOO_LARGE).length).toBeGreaterThan(0);
    expect(plain(screen.getByText(/^Em aberto /))).toContain(TOO_LARGE);
  });

  it("writes Valor muito grande in the parcelas, the baixas and the totals of one conta", async () => {
    serveTitle(() =>
      aTitle({
        amount: HUGE,
        open_amount: HUGE,
        installments: [anInstallment({ amount: HUGE, open: HUGE })],
        settlements: [aSettlement({ amount: HUGE, net: HUGE })],
        has_settlements: true,
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const parcelas = await screen.findByRole("table", { name: "Parcelas da conta" });
    expect(within(parcelas).getAllByText(TOO_LARGE).length).toBeGreaterThan(0);
    const baixas = screen.getByRole("table", { name: "Baixas da conta" });
    expect(within(baixas).getAllByText(TOO_LARGE).length).toBeGreaterThan(0);
  });

  it("writes Valor muito grande in the report", async () => {
    serveReport([
      aReportLine({ due: HUGE, done: HUGE }),
      aReportLine({ category_id: "i", category_name: "Venda de grão", kind: "income", due: 0, done: 5_000 }),
    ]);
    renderPage(<CategoryReportPage />);

    expect((await screen.findAllByText(TOO_LARGE)).length).toBeGreaterThan(0);
    expect(screen.queryByText(/R\$\s9\.007/)).not.toBeInTheDocument();
  });

  it("writes Valor muito grande for the value of a freight and of a purchase of supplies", async () => {
    serveFreights(() => [aFreight({ payment: { method: "fixed", rate: HUGE, measure: null, value: HUGE, due_on: "2026-11-20" } })]);
    renderPage(<FreightsPage />);
    const table = await screen.findByRole("table", { name: "Lista de fretes" });
    expect(within(table).getAllByText(TOO_LARGE).length).toBeGreaterThan(0);
  });

  it("writes Valor muito grande for the cost and the total of an item of supplies", async () => {
    server.use(http.get("/invoices", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } })));
    serveInputPurchase(() =>
      anInputPurchase({ total: HUGE, items: [anInputPurchaseItem({ cost: HUGE, quantity: HUGE })] }),
    );
    serveMovements(() => [
      aMovement({
        kind: "entry",
        origin: "input_purchase",
        origin_id: INPUT_PURCHASE_ID,
        lines: [aMovementLine({ quantity: 2_000_000 })],
      }),
    ]);
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    const items = await screen.findByRole("table", { name: "Itens da compra" });
    expect(within(items).getAllByText(TOO_LARGE).length).toBeGreaterThanOrEqual(2);
    expect(within(items).queryByText(/9\.007\.199/)).not.toBeInTheDocument();
  });

  it("writes the setting as text with the rate per saca", async () => {
    serveSettings(someSettings({ drying_cleaning_fee_per_sack: 300, withdrawal_markup_per_sack: 1_000 }));
    renderPage(<FinanceSettingsPage />);

    const fee = await screen.findByRole("textbox", { name: /^Taxa de secagem e limpeza por saca/ });
    expect(fee).toHaveValue("3,00");
    expect(screen.getByRole("textbox", { name: /^Acréscimo na compra para retirada por saca/ })).toHaveValue("10,00");
    await userEvent.clear(fee);
  });
});
