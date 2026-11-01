import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { restrictedTo } from "@/test/render";

import {
  CONTRACT_ID,
  PURCHASE_ID,
  SALE_ID,
  WITHDRAWAL_ID,
  aBoardPrice,
  aContract,
  aPurchase,
  aSale,
  aWithdrawal,
} from "../test/factories";
import {
  renderPage,
  serveBoardPrices,
  serveContract,
  serveContracts,
  serveNoInvoices,
  servePurchase,
  servePurchases,
  serveSale,
  serveSales,
  serveWithdrawal,
  serveWithdrawals,
} from "../test/helpers";
import { BoardPricesPage } from "./board-prices-page";
import { ContractCreatePage } from "./contract-form";
import { ContractPage } from "./contract-page";
import { ContractsPage } from "./contracts-page";
import { PurchasePage } from "./purchase-page";
import { PurchasesPage } from "./purchases-page";
import { SalePage } from "./sale-page";
import { SalesPage } from "./sales-page";
import { WithdrawalPage } from "./withdrawal-page";
import { WithdrawalsPage } from "./withdrawals-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("the filters of a member who may only read the list", () => {
  it("replaces the product filter of the lousa by the permission text", async () => {
    serveBoardPrices(() => [aBoardPrice()]);
    renderPage(<BoardPricesPage />, { membership: restrictedTo("board_price:read") });
    await screen.findByRole("table", { name: "Lousa em vigor agora" });
    expect(screen.getAllByText("Você não tem permissão para ver os produtos.").length).toBeGreaterThan(0);
  });

  it("replaces the partner, product and harvest filters of the contracts", async () => {
    serveContracts(() => [aContract()]);
    renderPage(<ContractsPage />, { membership: restrictedTo("contract:read") });
    await screen.findByRole("table", { name: "Lista de contratos de compra e venda" });
    await userEvent.click(screen.getByRole("button", { name: /Mais filtros/ }));
    expect(screen.getAllByText("Você não tem permissão para ver os parceiros.").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Você não tem permissão para ver os produtos.").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Você não tem permissão para ver as safras.").length).toBeGreaterThan(0);
    expect(screen.queryByRole("link", { name: "Novo contrato" })).not.toBeInTheDocument();
  });

  it("does the same in the purchases, sales and withdrawals, and keeps the other filters", async () => {
    servePurchases(() => [aPurchase()]);
    const purchases = renderPage(<PurchasesPage />, { membership: restrictedTo("purchase:read") });
    await screen.findByRole("table", { name: "Lista de compras de grão" });
    expect(screen.getAllByText("Você não tem permissão para ver os parceiros.").length).toBeGreaterThan(0);
    await userEvent.click(screen.getByRole("button", { name: /Mais filtros/ }));
    expect(screen.getAllByText("Você não tem permissão para ver os produtos.").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Você não tem permissão para ver as safras.").length).toBeGreaterThan(0);
    expect(screen.getByRole("combobox", { name: /Situação/ })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Registrar compra" })).not.toBeInTheDocument();
    purchases.unmount();

    serveSales(() => [aSale()]);
    const sales = renderPage(<SalesPage />, { membership: restrictedTo("sale:read") });
    await screen.findByRole("table", { name: "Lista de vendas" });
    expect(screen.getAllByText("Você não tem permissão para ver os parceiros.").length).toBeGreaterThan(0);
    sales.unmount();

    serveWithdrawals(() => [aWithdrawal()]);
    renderPage(<WithdrawalsPage />, { membership: restrictedTo("withdrawal:read") });
    await screen.findByRole("table", { name: "Lista de retiradas" });
    await userEvent.click(screen.getByRole("button", { name: /Mais filtros/ }));
    expect(screen.getAllByText("Você não tem permissão para ver os produtos.").length).toBeGreaterThan(0);
  });
});

describe("the row menu of a member who may only read", () => {
  it("offers only the way to the record in each list", async () => {
    serveContracts(() => [aContract()]);
    const contracts = renderPage(<ContractsPage />, { membership: restrictedTo("contract:read") });
    const first = await screen.findByRole("button", { name: "Ações do contrato com Produtor A" });
    await userEvent.click(first);
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver contrato"]);
    contracts.unmount();
  });

  it("offers a member who only reads a sale or a withdrawal no action and no invoice block", async () => {
    serveNoInvoices();
    serveSale(() => aSale({ status: "pending", buyer_id: null, buyer_name: null }));
    const sale = renderPage(<SalePage id={SALE_ID} />, { membership: restrictedTo("sale:read") });
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Pendente" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Definir comprador e preço|Cancelar venda|Estornar venda/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Ver o movimento|Ver o ticket/ })).not.toBeInTheDocument();
    sale.unmount();

    serveWithdrawal(() => aWithdrawal({ status: "pending", charge: null, title_id: null }));
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />, { membership: restrictedTo("withdrawal:read") });
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Sem taxa" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Definir taxa|Não cobrar/ })).not.toBeInTheDocument();
  });

  it("shows a purchase and a contract to a member without the lists inside, with plain names", async () => {
    serveNoInvoices();
    servePurchase(() => aPurchase());
    const purchase = renderPage(<PurchasePage id={PURCHASE_ID} />, { membership: restrictedTo("purchase:read") });
    expect(await screen.findByRole("heading", { level: 1, name: "Compra de Soja" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Produtor A" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Contrato de compra/ })).not.toBeInTheDocument();
    purchase.unmount();

    serveContract(() => aContract());
    renderPage(<ContractPage id={CONTRACT_ID} />, { membership: restrictedTo("contract:read") });
    expect(await screen.findByRole("heading", { level: 1, name: "Contrato de compra · Produtor A" })).toBeInTheDocument();
    expect(await screen.findByText("Você não tem permissão para ver as ligações.")).toBeInTheDocument();
    expect(await screen.findByText("Você não tem permissão para ver as entregas.")).toBeInTheDocument();
  });
});

describe("Novo contrato for a member who cannot read the pickers", () => {
  it("blocks the form with the text of each picker and an alert", async () => {
    renderPage(<ContractCreatePage />, { membership: restrictedTo("contract:create") });
    expect(await screen.findAllByText("Você não tem permissão para ver os parceiros.")).not.toHaveLength(0);
    expect(screen.getAllByText("Você não tem permissão para ver os produtos.").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Você não tem permissão para ver as safras.").length).toBeGreaterThan(0);
    expect(await screen.findByRole("button", { name: "Continuar" })).toBeDisabled();
  });
});
