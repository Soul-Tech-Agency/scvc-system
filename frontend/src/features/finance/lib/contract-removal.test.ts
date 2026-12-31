import { describe, expect, it } from "vitest";

import { REVERSAL, advancesOf, anAdvance } from "../test/contract-advances";
import { TITLE_ID, aContract, aSaleContract, sacks } from "../test/factories";
import { contractRemovalSteps, removalReason, removedWhen } from "./contract-removal";

const CHARGE = {
  owed_by: "partner",
  quantity: sacks(300),
  contract_price: 11_000,
  board_price: 12_500,
  suggested_amount: 450_000,
  amount: 450_000,
  title_id: TITLE_ID,
};

describe("contractRemovalSteps", () => {
  it("asks for nothing when nothing is tied to the contract", () => {
    expect(contractRemovalSteps(aContract())).toEqual([]);
    expect(contractRemovalSteps(aContract({ status: "closed" }))).toEqual([]);
    expect(contractRemovalSteps(aContract({ advances: advancesOf(anAdvance({ reversal: REVERSAL })) }))).toEqual([]);
  });

  it("goes in the order the server accepts", () => {
    const everything = { status: "closed", delivered: sacks(1), fixed: sacks(1), advances: advancesOf(anAdvance()) };
    expect(contractRemovalSteps(aSaleContract(everything))).toEqual([
      "settlements",
      "reopen",
      "loads",
      "fixations",
      "advance",
    ]);
  });

  it("asks to reopen only a closed contract", () => {
    expect(contractRemovalSteps(aContract({ delivered: sacks(1) }))).toEqual(["settlements", "loads"]);
    expect(contractRemovalSteps(aContract({ status: "closed", shortfall: CHARGE }))).toEqual(["settlements", "reopen"]);
  });

  it("takes the weight fixed by the loads of a purchase as loads, not as fixations", () => {
    expect(contractRemovalSteps(aContract({ delivered: sacks(1), fixed: sacks(1) }))).toEqual(["settlements", "loads"]);
  });

  it("knows the advance by its balance in the list and by its rows on the page, even used up", () => {
    expect(contractRemovalSteps(aContract({ advance_balance: 100 }))).toEqual(["settlements", "advance"]);
    expect(contractRemovalSteps(aContract({ advances: advancesOf(anAdvance({ balance: 0 })) }))).toEqual([
      "settlements",
      "advance",
    ]);
  });
});

describe("who removed a contract, when and why", () => {
  const removed = { deleted_at: "2027-01-10T15:00:00Z", removed_by_name: "Maria", removal_reason: "Digitado duas vezes." };

  it("says the three", () => {
    expect(removedWhen(removed)).toBe("por Maria em 10/01/2027");
    expect(removalReason(removed)).toBe("Digitado duas vezes.");
  });

  it("leaves out what the server doesn't know", () => {
    expect(removedWhen({ deleted_at: removed.deleted_at })).toBe("em 10/01/2027");
    expect(removalReason({ removal_reason: null })).toBe("Sem motivo registrado");
  });
});
