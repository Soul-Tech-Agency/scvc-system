import { describe, expect, it } from "vitest";

import { aGrainDebt, aHistoryEntry } from "../test/grain-debts";
import {
  HISTORY_ACTION_OPTIONS,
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
  waiveLimitText,
  waivedDoneText,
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

describe("a debt given up", () => {
  const residue = aGrainDebt({
    owner_name: "João",
    product_name: "Quirera",
    category: "cracked_corn",
    is_residue: true,
    open_quantity: 1_200_000,
  });

  it("is a donation when the product is quirera", () => {
    expect(plain(waiveLimitText(residue))).toBe("No máximo 1.200 kg (20,00 sc).");
    expect(plain(waivedDoneText(residue, 1_200_000, null))).toBe(
      "Doação de 1.200 kg de quirera a João registrada. A dívida foi encerrada.",
    );
    expect(plain(waivedDoneText(residue, 600_000, null))).toBe(
      "Doação de 600 kg de quirera a João registrada. Ficam 600 kg em aberto.",
    );
  });

  it("keeps its words for grain", () => {
    expect(plain(waiveLimitText(aGrainDebt()))).toBe("No máximo 300,00 sc.");
    expect(plain(waivedDoneText(aGrainDebt(), 18_000_000, null))).toBe(
      "300,00 sc de P1 não serão cobrados. A dívida foi encerrada.",
    );
  });

  it("is found by one filter, whatever the product", () => {
    expect(HISTORY_ACTION_OPTIONS).toContainEqual({ value: "waived", label: "Não cobrado ou doação" });
  });
});

describe("historyBadge", () => {
  it("follows the source, never a free choice", () => {
    expect(historyBadge(aHistoryEntry({ action: "charged" })).label).toBe("Cobrada");
    expect(historyBadge(aHistoryEntry({ action: "waived" })).label).toBe("Não cobrado");
    expect(historyBadge(aHistoryEntry({ action: "waived", is_residue: undefined })).label).toBe("Não cobrado");
    expect(historyBadge(aHistoryEntry({ action: "waived", is_residue: true })).label).toBe("Doação");
    expect(historyBadge(aHistoryEntry({ action: "charged", is_residue: true })).label).toBe("Cobrada");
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
