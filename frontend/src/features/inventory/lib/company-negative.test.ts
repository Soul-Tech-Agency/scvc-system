import { describe, expect, it } from "vitest";

import { aMovementLine } from "@/test/factories";

import { companyDestinationSubject, companyNegativeTitle, grainHarvestWhere } from "./company-negative";
import { companyNegativeConfirmText } from "./manual-reversal";

const nb = (text: string) => text.replace(/ (sc|kg|L)\b/g, " $1");

describe("company negative texts (#145)", () => {
  it("names the harvest, says sem safra, and falls back to nesta safra without a name", () => {
    expect(grainHarvestWhere("h1", "Soja 2025/26")).toBe("safra Soja 2025/26");
    expect(grainHarvestWhere(null, null)).toBe("sem safra");
    expect(grainHarvestWhere("h1", null)).toBe("nesta safra");
  });

  it("names the company's destination with its harvest (N8)", () => {
    expect(companyDestinationSubject("h2", "Soja 2026/27")).toBe("Estoque da companhia, safra Soja 2026/27,");
    expect(companyDestinationSubject(null, null)).toBe("Estoque da companhia, sem safra,");
  });

  it("says mais negativo only when the balance is already below zero", () => {
    expect(companyNegativeTitle(1)).toBe("O estoque da companhia vai ficar negativo");
    expect(companyNegativeTitle(null)).toBe("O estoque da companhia vai ficar negativo");
    expect(companyNegativeTitle(-1)).toBe("O estoque da companhia vai ficar mais negativo");
  });

  it("never writes 'Soja, safra' in the estorno text when the harvest name is missing", () => {
    const line = aMovementLine({ owner_id: null, harvest_id: "h1", harvest_name: null });
    const text = companyNegativeConfirmText(
      null,
      {
        index: 0,
        line: 0,
        product_id: "p",
        owner_id: null,
        harvest_id: "h1",
        unit: "kilogram",
        current: 4_000_000,
        resulting: -6_000_000,
      },
      line,
    );
    expect(text).toBe(
      nb(
        `Estoque da companhia em ${line.product_name}, nesta safra: hoje 66,67 sc (4.000 kg); depois do estorno, −100,00 sc (−6.000 kg). Estornar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo».`,
      ),
    );
  });
});
