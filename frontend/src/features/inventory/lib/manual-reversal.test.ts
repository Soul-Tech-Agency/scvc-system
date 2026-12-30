import { describe, expect, it } from "vitest";

import type { MovementLine } from "@/lib/records/movements";

import { manualReverseSuccess, negativeConfirmText, negativeTitle } from "./manual-reversal";

const line = (owner: Partial<MovementLine>) =>
  ({
    product_name: "Soja",
    category: "grain",
    unit: "kilogram",
    harvest_id: "h",
    harvest_name: "Soja 2025/26",
    ...owner,
  }) as MovementLine;
const own = line({ owner_id: null, owner_name: null });
const removed = line({ owner_id: "p", owner_name: null });
const balance = { resulting: -1_200_000 } as Parameters<typeof negativeConfirmText>[1];
const negative = [{ product_id: "s", owner_id: null, harvest_id: "h", quantity: -1_200_000 }];

function plain(text: string): string {
  return text.replace(/\u00a0/g, " ");
}

describe("undoing an increase that leaves a balance below zero", () => {
  it("names the company's stock when the line is the company's own", () => {
    expect(negativeTitle(own)).toBe("O estoque da companhia vai ficar negativo");
    expect(plain(negativeConfirmText(null, balance, own))).toBe(
      "O estoque da companhia em Soja na safra Soja 2025/26 vai ficar em −20,00 sc (−1.200 kg). Estornar assim? Depois, registre a entrada ou a transferência que falta.",
    );
    expect(plain(manualReverseSuccess("adjustment", negative, own))).toBe(
      "Ajuste estornado. O estoque da companhia ficou em −20,00 sc.",
    );
  });

  it("keeps the producer's words for a partner, a removed one included", () => {
    expect(negativeTitle(removed)).toBe("O saldo do produtor vai ficar negativo");
    expect(negativeConfirmText(null, balance, removed)).toContain("O saldo de Parceiro removido em Soja");
  });
});
