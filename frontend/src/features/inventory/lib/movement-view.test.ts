import { describe, expect, it } from "vitest";

import { aMovement, aMovementLine } from "@/test/factories";

import {
  isBetweenCompanies,
  movementHarvestText,
  movementOwnerText,
  movementQuantity,
  movementTitle,
  otherCompanySide,
} from "./movement-view";

const ACTIVE = "01960000-0000-7000-8000-0000000000c1";
const OTHER = "01960000-0000-7000-8000-0000000000c2";

const diesel = {
  product_name: "Diesel S10",
  category: "fuel",
  subcategory: "diesel_s10",
  unit: "liter",
  harvest_id: null,
  harvest_name: null,
};

describe("movement view", () => {
  it("reads a single-line exit of a supply used in a harvest", () => {
    const exit = aMovement({
      kind: "exit",
      origin: "manual",
      origin_id: null,
      transfer_purpose: null,
      used_in_harvest_id: "h1",
      used_in_harvest_name: "Soja 2025/26",
      lines: [aMovementLine({ ...diesel, quantity: -1_200_000, cost: -732_000 })],
    });

    expect(movementTitle(exit, ACTIVE)).toBe("Saída de Diesel S10");
    expect(movementOwnerText(exit, ACTIVE)).toBe("Estoque da companhia");
    expect(movementHarvestText(exit, ACTIVE)).toBe("Usado em Soja 2025/26");
    expect(movementQuantity(exit, ACTIVE)).toEqual({ value: -1_200_000, unit: "L", signed: true });
  });

  it("reads a grain entry by its harvest, or Sem safra", () => {
    const entry = aMovement({
      kind: "entry",
      lines: [aMovementLine({ owner_id: "p1", owner_name: "João da Silva" })],
    });
    const loose = aMovement({
      kind: "entry",
      lines: [aMovementLine({ owner_id: "p1", owner_name: null, harvest_id: null, harvest_name: null })],
    });

    expect(movementOwnerText(entry, ACTIVE)).toBe("João da Silva");
    expect(movementHarvestText(entry, ACTIVE)).toBe("Soja 2025/26");
    expect(movementOwnerText(loose, ACTIVE)).toBe("Parceiro removido");
    expect(movementHarvestText(loose, ACTIVE)).toBe("Sem safra");
  });

  it("reads a transfer inside the company from the side that loses to the side that gains", () => {
    const purchase = aMovement();
    const correction = aMovement({
      transfer_purpose: "correction",
      lines: [
        aMovementLine({ line: 1, owner_id: "p1", owner_name: "João da Silva", harvest_id: null, harvest_name: null, quantity: -8_000_000 }),
        aMovementLine({ line: 2, quantity: 8_000_000 }),
      ],
    });

    expect(isBetweenCompanies(purchase)).toBe(false);
    expect(otherCompanySide(purchase, ACTIVE)).toBeNull();
    expect(movementOwnerText(purchase, ACTIVE)).toBe("João da Silva → Estoque da companhia");
    expect(movementHarvestText(purchase, ACTIVE)).toBe("Soja 2025/26");
    expect(movementHarvestText(correction, ACTIVE)).toBe("Sem safra → Soja 2025/26");
    expect(movementQuantity(purchase, ACTIVE)).toEqual({ value: 12_000_000, unit: "kg", signed: false });
  });

  it("names the other company on a transfer between companies, from either side", () => {
    const otherLine = aMovementLine({
      line: 2,
      company_id: OTHER,
      company_name: "Cerealista Filial",
      product_id: null,
      product_name: null,
      category: null,
      subcategory: null,
      unit: null,
      harvest_id: null,
      harvest_name: null,
    });
    const between = aMovement({
      transfer_purpose: null,
      origin: "manual",
      origin_id: null,
      lines: [aMovementLine({ line: 1, quantity: -5_000_000 }), otherLine],
    });

    expect(isBetweenCompanies(between)).toBe(true);
    expect(movementOwnerText(between, ACTIVE)).toBe("Estoque da companhia → Cerealista Filial");
    expect(movementHarvestText(between, ACTIVE)).toBe("Soja 2025/26");
    expect(otherCompanySide(between, ACTIVE)).toBe("to");
    expect(movementTitle(between, ACTIVE)).toBe("Transferência de Soja");

    const seenFromTheOther = aMovement({
      ...between,
      lines: [
        { ...otherLine, line: 1, quantity: -5_000_000 },
        aMovementLine({ line: 2, quantity: 5_000_000 }),
      ],
    });
    expect(movementOwnerText(seenFromTheOther, ACTIVE)).toBe("Cerealista Filial → Estoque da companhia");
    expect(movementHarvestText(seenFromTheOther, ACTIVE)).toBe("Soja 2025/26");
    expect(otherCompanySide(seenFromTheOther, ACTIVE)).toBe("from");
    expect(movementTitle(seenFromTheOther, ACTIVE)).toBe("Transferência de Soja");

    const removed = aMovement({ ...between, lines: [between.lines[0], { ...otherLine, company_name: null }] });
    expect(movementOwnerText(removed, ACTIVE)).toBe("Estoque da companhia → Outra companhia");
  });

  it("reads a reversal of a transfer the other way around", () => {
    const reversal = aMovement({
      kind: "reversal",
      origin: "reversal",
      origin_id: "m1",
      transfer_purpose: "purchase",
      lines: [
        aMovementLine({ line: 1, owner_id: "p1", owner_name: "João da Silva", quantity: 12_000_000 }),
        aMovementLine({ line: 2, quantity: -12_000_000 }),
      ],
    });

    expect(movementTitle(reversal, ACTIVE)).toBe("Estorno de Soja");
    expect(movementOwnerText(reversal, ACTIVE)).toBe("Estoque da companhia → João da Silva");
  });
});
