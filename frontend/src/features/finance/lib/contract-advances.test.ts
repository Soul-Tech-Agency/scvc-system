import { describe, expect, it } from "vitest";

import { REVERSAL, advancesOf, anAdvance } from "../test/contract-advances";
import { aContract, aContractByValue, aSaleContract, aTransaction, sacks } from "../test/factories";
import {
  advanceBalanceText,
  advanceOfEntry,
  advanceReversalText,
  contractRemovalHint,
  hasSacksWithoutPrice,
  registeredByText,
  reverseAdvanceDescription,
} from "./contract-advances";

const plain = (text: string | null) => text?.replace(/\s/g, " ");

describe("advanceBalanceText", () => {
  it("says what is left to deduct while the contract is open", () => {
    expect(plain(advanceBalanceText(aContract({ advance_balance: 2_000_000 })))).toBe("Adiantamento a abater: R$ 20.000,00");
    expect(plain(advanceBalanceText(aSaleContract({ advance_balance: 2_000_000 })))).toBe(
      "Adiantamento a abater: R$ 20.000,00",
    );
  });

  it("says whose the balance is once the contract is closed", () => {
    const closed = { status: "closed", advance_balance: 800_000 };
    expect(plain(advanceBalanceText(aContract(closed)))).toBe("Saldo do produtor: R$ 8.000,00");
    expect(plain(advanceBalanceText(aSaleContract(closed)))).toBe("Saldo do comprador: R$ 8.000,00");
  });

  it("says nothing without a balance", () => {
    expect(advanceBalanceText(aContract())).toBeNull();
    expect(advanceBalanceText(aContract({ advance_balance: null }))).toBeNull();
    expect(advanceBalanceText(aContract({ advance_balance: 0 }))).toBeNull();
  });
});

describe("contractRemovalHint", () => {
  it("names the deliveries first, then a live advance", () => {
    const advances = advancesOf(anAdvance());
    expect(contractRemovalHint(aContract({ delivered: sacks(1), advances }))).toBe("Tem entregas ou fixações.");
    expect(contractRemovalHint(aContract({ fixed: sacks(1) }))).toBe("Tem entregas ou fixações.");
    expect(contractRemovalHint(aContract({ advances }))).toBe("Tem adiantamento.");
    expect(contractRemovalHint(aContract({ advance_balance: 100 }))).toBe("Tem adiantamento.");
  });

  it("keeps an advance used up to the last cent, and lets go of a reversed one", () => {
    expect(contractRemovalHint(aContract({ advances: advancesOf(anAdvance({ balance: 0 })) }))).toBe("Tem adiantamento.");
    expect(contractRemovalHint(aContract({ advances: advancesOf(anAdvance({ reversal: REVERSAL })) }))).toBeNull();
    expect(contractRemovalHint(aContract())).toBeNull();
  });
});

describe("hasSacksWithoutPrice", () => {
  it.each([
    ["a price already agreed", aContract(), false],
    ["a value agreed instead of sacas", aContractByValue(), false],
    ["sacas still to fix", aSaleContract({ fixed: sacks(100) }), true],
    ["no quantity agreed", aSaleContract({ quantity: null }), true],
    ["a load still without a price", aSaleContract({ fixed: sacks(10_000), unpriced_delivered: sacks(5) }), true],
    ["everything fixed", aSaleContract({ fixed: sacks(10_000), unpriced_delivered: 0 }), false],
  ])("with %s", (_, contract, expected) => {
    expect(hasSacksWithoutPrice(contract)).toBe(expected);
  });
});

describe("the sentences of an advance", () => {
  it("says who registered and reversed it, also when the person left the company", () => {
    expect(registeredByText({ created_by_name: "Ana Exemplo", notes: "Sinal da safra" })).toBe(
      "Registrado por Ana Exemplo · “Sinal da safra”",
    );
    expect(registeredByText({ created_by_name: null })).toBe("Registrado por (não é mais membro)");
    expect(advanceReversalText(REVERSAL)).toBe("por Bruno Exemplo em 20/03/2026. Motivo: Lançado no contrato errado.");
    expect(advanceReversalText({ ...REVERSAL, by_name: null })).toMatch(/^por \(não é mais membro\) em /);
  });

  it("leaves the account out when the member can't read it", () => {
    expect(reverseAdvanceDescription(anAdvance())).toBe(
      "O lançamento de 05/03/2026 sai da conta Sicredi Principal. O adiantamento fica no histórico como Estornado.",
    );
    expect(reverseAdvanceDescription(anAdvance({ account_name: null }))).toBe(
      "O lançamento de 05/03/2026 sai da conta. O adiantamento fica no histórico como Estornado.",
    );
  });
});

describe("advanceOfEntry", () => {
  it("finds no advance in an entry the API says nothing about", () => {
    expect(advanceOfEntry(aTransaction())).toBeNull();
    expect(advanceOfEntry({ ...aTransaction(), contract_advance: { contract_id: "c1", linked: true } })).toEqual({
      contract_id: "c1",
      linked: true,
    });
  });
});
