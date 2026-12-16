import { describe, expect, it } from "vitest";

import { aGrainDebt, aHistoryEntry } from "../test/grain-debts";
import {
  chargedStatusText,
  debtLine,
  debtName,
  debtUnit,
  historyBadge,
  negativeTotalText,
  openCountText,
  openTabLabel,
  openTabName,
  productHarvestText,
  valueOf,
} from "./grain-debts";

function plain(text: string): string {
  return text.replace(/\u00a0/g, " ");
}

describe("grain debt texts", () => {
  it("names the debt by owner, product and harvest", () => {
    const debt = aGrainDebt();
    expect(debtName(debt)).toBe("P1, Milho, Milho 2025/26");
    expect(plain(debtLine(debt))).toBe("P1 · Milho · Milho 2025/26 · deve 300,00 sc");
    expect(productHarvestText(aGrainDebt({ harvest_id: null, harvest_name: null }))).toBe("Milho · Sem safra");
    expect(debtName(aGrainDebt({ owner_name: null }))).toBe("Parceiro removido, Milho, Milho 2025/26");
  });

  it("counts the open debts", () => {
    expect(openCountText(1)).toBe("1 dívida em aberto");
    expect(openCountText(3)).toBe("3 dívidas em aberto");
    expect(openTabLabel(3)).toBe("Em aberto (3)");
    expect(openTabName(3)).toBe("Em aberto, 3");
    expect(openTabLabel(undefined)).toBe("Em aberto");
  });

  it("says the negative total with the minus sign", () => {
    expect(plain(negativeTotalText("Milho", -94_800_000, "sc"))).toBe(
      "O total de Milho no sistema está negativo (−1.580,00 sc). Falta registrar entradas (estoque anterior ao sistema ou grão vindo da fazenda): confira antes de decidir sobre as dívidas.",
    );
  });

  it("announces the charge and what is left", () => {
    expect(chargedStatusText("P1", 2)).toBe("Dívida de P1 cobrada. Restam 2 dívidas em aberto.");
    expect(chargedStatusText("P1", 1)).toBe("Dívida de P1 cobrada. Resta 1 dívida em aberto.");
    expect(chargedStatusText("P1", 0)).toBe("Dívida de P1 cobrada. Nenhuma dívida em aberto.");
    expect(plain(chargedStatusText("P1", 3, { left: 12_000_000, unit: "sc" }))).toBe(
      "Dívida de P1 cobrada em parte. Ficam 200,00 sc em aberto.",
    );
    expect(plain(chargedStatusText("P1", 3, { left: 250_000, unit: "L" }))).toBe(
      "Dívida de P1 cobrada em parte. Ficam 250 L em aberto.",
    );
  });

  it("uses sacas only for grain in kilograms", () => {
    expect(debtUnit({ unit: "kilogram", category: "grain" })).toBe("sc");
    expect(debtUnit({ unit: "kilogram", category: "fertilizer" })).toBe("kg");
    expect(debtUnit({ unit: "liter", category: "fuel" })).toBe("L");
  });
});

describe("historyBadge", () => {
  it("follows the source, never a free choice", () => {
    expect(historyBadge(aHistoryEntry({ action: "charged" })).label).toBe("Cobrada");
    expect(historyBadge(aHistoryEntry({ action: "waived" })).label).toBe("Não cobrado");
    expect(historyBadge(aHistoryEntry({ action: "paid_with_grain", source: "offset" })).label).toBe("Quitada com grão");
    expect(historyBadge(aHistoryEntry({ action: "paid_with_grain", source: "delivery" })).label).toBe(
      "Quitada com grão",
    );
    expect(historyBadge(aHistoryEntry({ action: "covered", source: "correction_from_partner" })).label).toBe(
      "Coberta por outro parceiro",
    );
    expect(historyBadge(aHistoryEntry({ action: "covered", source: "manual" })).label).toBe(
      "Coberta por lançamento manual",
    );
    expect(historyBadge(aHistoryEntry({ action: "covered", source: "sale" })).label).toBe("Vendida ao parceiro");
  });
});

describe("valueOf", () => {
  it("rounds half up to the cent with integer math", () => {
    expect(valueOf(6_000_000, 6_000)).toBe(600_000);
    expect(valueOf(30_000, 1)).toBe(1);
    expect(valueOf(29_999, 1)).toBe(0);
    expect(valueOf(18_000_000, 6_001)).toBe(1_800_300);
  });
});
