import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { renderInCompany, restrictedTo } from "@/test/render";

import type { Sale } from "../api/sales";
import { SALE_CONTRACT_ID, aBrokerage, aSale, aSaleAllocation, aSaleContract, sacks } from "../test/factories";
import {
  CancelSaleDialog,
  GRAIN_STAYS_OUT_TEXT,
  NOT_CHARGE_GRAIN_TEXT,
  NotChargeDialog,
  PAID_COMMISSION_STAYS_TEXT,
} from "./commercial-dialogs";
import { BROKER_TEXTS, removesPaidBroker } from "./contract-broker-fields";
import { overContractText } from "./sale-price-dialog";

describe("inline warnings", () => {
  it("warns how much a sale passes the contract, only when it does", () => {
    const contract = aSaleContract({ quantity: sacks(500), delivered: sacks(400) });
    const sale = { quantity: sacks(200), contract_id: null, allocations: [] };
    expect(overContractText(sale, contract)).toMatch(/^Passa 100,00\ssc do contrato\. Confira o preço das sacas a mais\.$/);
    expect(overContractText({ ...sale, quantity: sacks(100) }, contract)).toBeNull();
    expect(overContractText({ ...sale, contract_id: SALE_CONTRACT_ID }, contract)).toBeNull();
    expect(overContractText(sale, { ...contract, quantity: null })).toBeNull();
  });

  it("counts once the part of a split sale already on the contract", () => {
    const contract = aSaleContract({ quantity: sacks(1000), delivered: sacks(900) });
    const part = { contract_id: contract.id, quantity: sacks(150) } as Sale["allocations"][number];
    const sale = { quantity: sacks(300), contract_id: null, allocations: [part] };
    expect(overContractText(sale, contract)).toMatch(/^Passa 50,00\ssc do contrato\./);
  });

  it("warns only when a broker with a payment leaves the contract", () => {
    expect(BROKER_TEXTS.paidRemoved).toBe("A comissão deste corretor já tem pagamento.");
    const paid = aSaleContract({ brokerage: aBrokerage({ title_has_settlements: true }) });
    const unpaid = aSaleContract({ brokerage: aBrokerage({ title_has_settlements: false }) });
    expect(removesPaidBroker(paid, null)).toBe(true);
    expect(removesPaidBroker(paid, paid.brokerage?.broker_id ?? null)).toBe(false);
    expect(removesPaidBroker(unpaid, null)).toBe(false);
  });

  it.each([
    ["exit", "dialog"],
    ["transfer", "alertdialog"],
  ])("tells in the cancel dialog of a sale by %s that the grain does not come back", (movement_kind, role) => {
    renderInCompany(<CancelSaleDialog sale={aSale({ movement_kind })} open onOpenChange={() => {}} />);
    expect(screen.getByRole(role)).toHaveAccessibleDescription(expect.stringContaining(GRAIN_STAYS_OUT_TEXT));
  });

  it("tells in the cancel dialog, only of a sale in a contract, that a paid commission stays", () => {
    const { unmount } = renderInCompany(
      <CancelSaleDialog sale={aSale({ allocations: [aSaleAllocation()] })} open onOpenChange={() => {}} />,
    );
    expect(screen.getByText(PAID_COMMISSION_STAYS_TEXT)).toBeInTheDocument();
    unmount();
    renderInCompany(<CancelSaleDialog sale={aSale({ allocations: [] })} open onOpenChange={() => {}} />);
    expect(screen.queryByText(PAID_COMMISSION_STAYS_TEXT)).not.toBeInTheDocument();
  });

  it("links the exit to be undone only for who can undo it", () => {
    const sale = aSale();
    const { unmount } = renderInCompany(<CancelSaleDialog sale={sale} open onOpenChange={() => {}} />);
    expect(screen.getByRole("link", { name: "Ir para o movimento da saída" })).toHaveAttribute(
      "href",
      `/estoque/movimentos/${sale.movement_id}`,
    );
    unmount();
    renderInCompany(<CancelSaleDialog sale={sale} open onOpenChange={() => {}} />, {
      membership: restrictedTo("sale:update", "movement:read"),
    });
    expect(screen.queryByRole("link", { name: "Ir para o movimento da saída" })).not.toBeInTheDocument();
  });

  it("links the exit ticket only for who can read and update tickets", () => {
    const sale = aSale({ ticket_id: "t1" });
    const link = () => screen.queryByRole("link", { name: "Ir para o ticket da saída" });
    for (const [permissions, shown] of [
      [["ticket:read", "ticket:update"], true],
      [["ticket:read", "movement:create"], false],
      [["ticket:update"], false],
    ] as const) {
      const { unmount } = renderInCompany(<CancelSaleDialog sale={sale} open onOpenChange={() => {}} />, {
        membership: restrictedTo("sale:update", ...permissions),
      });
      expect(link() !== null).toBe(shown);
      unmount();
    }
  });

  it("tells in the não cobrar dialog what to do only if the grain did not leave", () => {
    renderInCompany(<NotChargeDialog withdrawal={{ id: "w1", title_id: null }} open onOpenChange={() => {}} />);
    expect(screen.getByRole("alertdialog")).toHaveAccessibleDescription(expect.stringContaining(NOT_CHARGE_GRAIN_TEXT));
  });
});
