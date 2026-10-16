import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { aPartner } from "@/test/factories";

import {
  BUYER_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  SALE_ID,
  aBoardPrice,
  aContract,
  aPurchase,
  aSale,
  aSaleContract,
  sacks,
} from "../test/factories";
import {
  renderPage,
  serveBoardPrices,
  serveContract,
  serveContracts,
  serveNoInvoices,
  servePartners,
  servePurchase,
  serveSale,
} from "../test/helpers";
import { PurchasePage } from "./purchase-page";
import { SalePage } from "./sale-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const noContract = {
  contract_id: null,
  contract_kind: null,
  contract_partner_name: null,
  contract_pricing: null,
  contract_price_per_sack: null,
  contract_premium: null,
  contract_quantity: null,
  contract_payment_modality: null,
};

describe("the only open contract is the default of the contract field", () => {
  it("preselects the only open sale contract of the buyer in the dialog of a sale", async () => {
    serveNoInvoices();
    servePartners([aPartner({ id: BUYER_ID, name: "Empresa B" })]);
    const only = aSaleContract({ pricing: "fixed", price_per_sack: 6_500, payment_modality: "on_delivery", payment_term_days: null });
    serveContracts(() => [only]);
    serveContract(() => only);
    serveSale(() =>
      aSale({
        ...noContract,
        status: "pending",
        price_per_sack: null,
        value: null,
        unpriced_quantity: sacks(600),
        items: [
          {
            quantity: sacks(600),
            price_per_sack: null,
            value: null,
            board_price: null,
            board_price_effective_at: null,
            board_price_id: null,
            fixation_id: null,
            fixation_fixed_on: null,
            fixation_receivable_id: null,
            fixation_receivable_amount: null,
            fixation_receivable_status: null,
          },
        ],
      }),
    );
    renderPage(<SalePage id={SALE_ID} />);
    const status = (await screen.findByRole("heading", { level: 2, name: "Situação: Pendente" })).closest("[role='status']");
    await userEvent.click(within(status as HTMLElement).getByRole("button", { name: "Definir comprador e preço" }));
    const dialog = await screen.findByRole("dialog", { name: "Definir o comprador e o preço" });
    await userEvent.click(within(dialog).getByRole("radio", { name: "Contrato de venda" }));
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Contrato" })).toHaveTextContent(/Contrato de venda/),
    );
  });

  it("preselects the only open purchase contract of the producer in the dialog of the price", async () => {
    serveNoInvoices();
    const only = aContract({ pricing: "fixed", price_per_sack: 6_000, partner_id: PRODUCER_ID });
    serveContracts(() => [only]);
    serveContract(() => only);
    serveBoardPrices(() => [aBoardPrice({ effective_at: "2026-03-08T11:00:00Z", price_per_sack: 12_000 })]);
    servePurchase(() =>
      aPurchase({
        ...noContract,
        status: "pending",
        value: null,
        purchased_on: "2026-03-08",
        stock_movement_id: "01960000-0000-7000-8000-0000000004a1",
        items: [
          { quantity: sacks(200), price_per_sack: null, value: null, board_price: null, board_price_effective_at: null, board_price_id: null },
        ],
      }),
    );
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    const status = (await screen.findByRole("heading", { level: 2, name: "Situação: Sem preço" })).closest("[role='status']");
    await userEvent.click(within(status as HTMLElement).getByRole("button", { name: "Definir preço" }));
    const dialog = await screen.findByRole("dialog", { name: "Definir o preço da compra de Soja" });
    await userEvent.click(within(dialog).getByRole("radio", { name: "Por um contrato" }));
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Contrato" })).toHaveTextContent(/Contrato de compra/),
    );
  });
});
