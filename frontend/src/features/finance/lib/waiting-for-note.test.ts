import { describe, expect, it } from "vitest";

import {
  guideWaitingText,
  timeLeftText,
  waitingForNotePath,
  waitingInPaidText,
  waitingSummary,
} from "./waiting-for-note";

const TODAY = "2026-12-10";

function plain(text: string | null): string | null {
  return text && text.replace(/\u00a0/g, " ");
}

describe("waiting for note lib", () => {
  it("sums what waits, with one and with many", () => {
    expect(plain(waitingSummary({ purchases_count: 14, amount: 241_230 }, 3))).toBe(
      "14 compras · R$ 2.412,30 de imposto · 3 guias",
    );
    expect(plain(waitingSummary({ purchases_count: 1, amount: 32_600 }, 1))).toBe(
      "1 compra · R$ 326,00 de imposto · 1 guia",
    );
  });

  it.each([
    ["2026-12-18", "Ainda dá tempo de conferir: vence em 8 dias."],
    ["2026-12-12", "Ainda dá tempo de conferir: vence em 2 dias."],
    ["2026-12-11", "Ainda dá tempo de conferir: vence amanhã."],
    ["2026-12-10", "Ainda dá tempo de conferir: vence hoje."],
    ["2026-12-09", null],
    ["2027-01-20", "Ainda dá tempo de conferir: vence em 41 dias."],
  ])("says how long there is until %s", (dueOn, text) => {
    expect(timeLeftText(dueOn, TODAY)).toBe(text);
  });

  it("counts the purchases that wait in paid guides", () => {
    expect(waitingInPaidText(1)).toBe("Há também 1 compra sem nota em guias já pagas.");
    expect(waitingInPaidText(27)).toBe("Há também 27 compras sem nota em guias já pagas.");
  });

  it("asks to check before paying only while there is something to pay (AC-5, M-2)", () => {
    expect(plain(guideWaitingText({ purchases_count: 3, amount: 58_680 }, false))).toBe(
      "3 compras desta guia estão à espera de nota (R$ 586,80). Confira antes de pagar.",
    );
    expect(plain(guideWaitingText({ purchases_count: 1, amount: 32_600 }, false))).toBe(
      "1 compra desta guia está à espera de nota (R$ 326,00). Confira antes de pagar.",
    );
    expect(plain(guideWaitingText({ purchases_count: 3, amount: 58_680 }, true))).toBe(
      "3 compras desta guia estão à espera de nota (R$ 586,80).",
    );
  });

  it("leads from the guide to its purchases, paid or not", () => {
    expect(waitingForNotePath("g1", false)).toBe(
      "/financeiro/impostos-retidos?nota_guia=g1#compras-a-espera-de-nota",
    );
    expect(waitingForNotePath("g1", true)).toBe(
      "/financeiro/impostos-retidos?nota_guias=pagas&nota_guia=g1#compras-a-espera-de-nota",
    );
  });
});
