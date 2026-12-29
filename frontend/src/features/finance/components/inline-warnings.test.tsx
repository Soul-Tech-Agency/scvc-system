import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { renderInCompany } from "@/test/render";

import { SALE_CONTRACT_ID, aBrokerage, aSale, aSaleContract, sacks } from "../test/factories";
import { CancelSaleDialog, GRAIN_STAYS_OUT_TEXT, NotChargeDialog } from "./commercial-dialogs";
import { removesPaidBroker } from "./contract-broker-fields";
import { overContractText } from "./sale-price-dialog";

describe("inline warnings", () => {
  it("warns how much a sale passes the contract, only when it does", () => {
    const contract = aSaleContract({ quantity: sacks(500), delivered: sacks(400) });
    const sale = { quantity: sacks(200), contract_id: null };
    expect(overContractText(sale, contract)).toMatch(/^Passa 100,00\ssc do contrato\. Confira o preço das sacas a mais\.$/);
    expect(overContractText({ ...sale, quantity: sacks(100) }, contract)).toBeNull();
    expect(overContractText({ ...sale, contract_id: SALE_CONTRACT_ID }, contract)).toBeNull();
    expect(overContractText(sale, { ...contract, quantity: null })).toBeNull();
  });

  it("warns only when a broker already paid leaves the contract", () => {
    const paid = aSaleContract({ brokerage: aBrokerage({ title_has_settlements: true }) });
    const unpaid = aSaleContract({ brokerage: aBrokerage({ title_has_settlements: false }) });
    expect(removesPaidBroker(paid, null)).toBe(true);
    expect(removesPaidBroker(paid, paid.brokerage?.broker_id ?? null)).toBe(false);
    expect(removesPaidBroker(unpaid, null)).toBe(false);
  });

  it("tells in the cancel sale dialog that the grain does not come back", () => {
    renderInCompany(<CancelSaleDialog sale={aSale()} open onOpenChange={() => {}} />);
    expect(screen.getByRole("alertdialog")).toHaveAccessibleDescription(expect.stringContaining(GRAIN_STAYS_OUT_TEXT));
  });

  it("tells in the não cobrar dialog that the grain does not come back", () => {
    renderInCompany(<NotChargeDialog withdrawal={{ id: "w1", title_id: null }} open onOpenChange={() => {}} />);
    expect(screen.getByRole("alertdialog")).toHaveAccessibleDescription(expect.stringContaining(GRAIN_STAYS_OUT_TEXT));
  });
});
