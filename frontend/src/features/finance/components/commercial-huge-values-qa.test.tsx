import { configure, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import {
  PURCHASE_ID,
  SALE_CONTRACT_ID,
  SALE_ID,
  WITHDRAWAL_ID,
  aBoardPrice,
  aContract,
  aContractLink,
  aFixation,
  aLinkedContract,
  aPurchase,
  aSale,
  aSaleContract,
  aWithdrawal,
} from "../test/factories";
import {
  renderPage,
  serveBoardPrices,
  serveContract,
  serveContractLinks,
  serveContracts,
  serveFixations,
  serveNoInvoices,
  servePurchase,
  servePurchases,
  serveSale,
  serveSales,
  serveWithdrawal,
  serveWithdrawals,
} from "../test/helpers";
import { BoardPricesPage } from "./board-prices-page";
import { ContractPage } from "./contract-page";
import { ContractsPage } from "./contracts-page";
import { PurchasePage } from "./purchase-page";
import { PurchasesPage } from "./purchases-page";
import { SalePage } from "./sale-page";
import { SalesPage } from "./sales-page";
import { WithdrawalPage } from "./withdrawal-page";
import { WithdrawalsPage } from "./withdrawals-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const HUGE = 9_007_199_254_740_993;

describe("values beyond what the browser keeps exact", () => {
  it("writes Valor muito grande in the lousa instead of a rounded price", async () => {
    serveBoardPrices(() => [aBoardPrice({ price_per_sack: HUGE })]);
    renderPage(<BoardPricesPage />);
    const table = await screen.findByRole("table", { name: "Lousa em vigor agora" });
    expect(within(table).getAllByText("Valor muito grande").length).toBeGreaterThan(0);
  });

  it("writes Valor muito grande in the contracts list, with its sacas, and keeps the list", async () => {
    serveContracts(() => [
      aContract({ quantity: HUGE, delivered: HUGE, covered: HUGE, uncovered: 0, margin_per_sack: HUGE, margin_total: null }),
      aSaleContract({ price_per_sack: HUGE, pricing: "fixed", fixed: HUGE }),
    ]);
    renderPage(<ContractsPage />);
    expect(await screen.findByRole("table", { name: "Lista de contratos de compra e venda" })).toBeInTheDocument();
    expect(screen.getAllByText("Valor muito grande").length).toBeGreaterThan(0);
  });

  it("writes Valor muito grande in the page of a contract and of its fixations and links", async () => {
    const big = aSaleContract({ quantity: HUGE, delivered: HUGE, fixed: HUGE, covered: HUGE, uncovered: 0, unpriced_delivered: HUGE });
    serveContract(() => big);
    serveFixations(() => [aFixation({ quantity: HUGE, price_per_sack: HUGE, receivable_amount: HUGE })]);
    serveContractLinks(() => [
      aContractLink({ quantity: HUGE, sale_contract: aLinkedContract({ id: SALE_CONTRACT_ID, price_per_sack: HUGE }) }),
    ]);
    serveSales(() => [aSale({ quantity: HUGE, value: HUGE })]);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: /^Contrato de venda/ })).toBeInTheDocument();
    expect((await screen.findAllByText("Valor muito grande")).length).toBeGreaterThan(0);
  });

  it("writes Valor muito grande in the lists and pages of purchases, sales and withdrawals", async () => {
    serveNoInvoices();
    servePurchases(() => [aPurchase({ quantity: HUGE, value: HUGE })]);
    const purchases = renderPage(<PurchasesPage />);
    expect(await screen.findByRole("table", { name: "Lista de compras de grão" })).toBeInTheDocument();
    expect(screen.getAllByText("Valor muito grande").length).toBeGreaterThan(0);
    purchases.unmount();

    serveSales(() => [aSale({ quantity: HUGE, value: HUGE, price_per_sack: HUGE })]);
    const sales = renderPage(<SalesPage />);
    expect(await screen.findByRole("table", { name: "Lista de vendas" })).toBeInTheDocument();
    expect(screen.getAllByText("Valor muito grande").length).toBeGreaterThan(0);
    sales.unmount();

    serveWithdrawals(() => [aWithdrawal({ quantity: HUGE, charge: { fee_per_sack: HUGE, value: HUGE } })]);
    const withdrawals = renderPage(<WithdrawalsPage />);
    expect(await screen.findByRole("table", { name: "Lista de retiradas" })).toBeInTheDocument();
    expect(screen.getAllByText("Valor muito grande").length).toBeGreaterThan(0);
    withdrawals.unmount();

    servePurchase(() => aPurchase({ quantity: HUGE, value: HUGE }));
    const purchase = renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Compra de Soja" })).toBeInTheDocument();
    expect((await screen.findAllByText("Valor muito grande")).length).toBeGreaterThan(0);
    purchase.unmount();

    serveSale(() => aSale({ quantity: HUGE, value: HUGE }));
    const sale = renderPage(<SalePage id={SALE_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Venda de Soja" })).toBeInTheDocument();
    expect((await screen.findAllByText("Valor muito grande")).length).toBeGreaterThan(0);
    sale.unmount();

    serveWithdrawal(() => aWithdrawal({ quantity: HUGE, charge: { fee_per_sack: HUGE, value: HUGE } }));
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Retirada de Milho" })).toBeInTheDocument();
    expect((await screen.findAllByText("Valor muito grande")).length).toBeGreaterThan(0);
  });
});
