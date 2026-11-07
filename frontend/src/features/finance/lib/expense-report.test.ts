import { describe, expect, it } from "vitest";

import {
  formatAmount,
  formatSignedAmount,
  changeSentence,
  daysInRange,
  defaultExpensePeriod,
  expensePeriodLabel,
  expensePeriodParams,
  expensePeriodRange,
  formatChangePercent,
  formatShare,
  isCurrentOrLater,
  parseExpensePeriod,
  periodOfKind,
  rangeError,
  rangeLabel,
  recentQuarters,
  shortChangeSentence,
  stepExpensePeriod,
  topLines,
} from "./expense-report";

const none = { periodo: null, mes: null, trimestre: null, ano: null, de: null, ate: null };

describe("expense report period", () => {
  it("defaults to the last closed month", () => {
    expect(defaultExpensePeriod("2026-11-07")).toEqual({ kind: "mes", month: "2026-10" });
    expect(defaultExpensePeriod("2026-01-15")).toEqual({ kind: "mes", month: "2025-12" });
  });

  it("reads and writes each kind in the URL", () => {
    for (const period of [
      { kind: "mes", month: "2026-10" },
      { kind: "trimestre", year: 2026, quarter: 3 },
      { kind: "ano", year: 2025 },
      { kind: "datas", from: "2026-10-10", to: "2026-10-24" },
    ] as const) {
      expect(parseExpensePeriod(expensePeriodParams(period))).toEqual(period);
    }
  });

  it("ignores broken or out-of-limit parameters", () => {
    expect(parseExpensePeriod(none)).toBeNull();
    expect(parseExpensePeriod({ ...none, periodo: "mes", mes: "2026-13" })).toBeNull();
    expect(parseExpensePeriod({ ...none, periodo: "trimestre", trimestre: "2026-5" })).toBeNull();
    expect(parseExpensePeriod({ ...none, periodo: "datas", de: "2026-10-24", ate: "2026-10-10" })).toBeNull();
    expect(parseExpensePeriod({ ...none, periodo: "datas", de: "2025-01-01", ate: "2026-01-02" })).toBeNull();
  });

  it("turns each kind into its dates", () => {
    expect(expensePeriodRange({ kind: "mes", month: "2024-02" })).toEqual({ from: "2024-02-01", to: "2024-02-29" });
    expect(expensePeriodRange({ kind: "trimestre", year: 2026, quarter: 4 })).toEqual({
      from: "2026-10-01",
      to: "2026-12-31",
    });
    expect(expensePeriodRange({ kind: "ano", year: 2026 })).toEqual({ from: "2026-01-01", to: "2026-12-31" });
  });

  it("names periods in words", () => {
    expect(expensePeriodLabel({ kind: "mes", month: "2026-10" })).toBe("outubro de 2026");
    expect(expensePeriodLabel({ kind: "trimestre", year: 2026, quarter: 3 })).toBe("3º trimestre de 2026");
    expect(expensePeriodLabel({ kind: "ano", year: 2026 })).toBe("2026");
    expect(expensePeriodLabel({ kind: "datas", from: "2026-10-10", to: "2026-10-24" })).toBe(
      "10/10/2026 a 24/10/2026",
    );
  });

  it("steps by one unit across year ends", () => {
    expect(stepExpensePeriod({ kind: "mes", month: "2026-01" }, -1)).toEqual({ kind: "mes", month: "2025-12" });
    expect(stepExpensePeriod({ kind: "trimestre", year: 2026, quarter: 4 }, 1)).toEqual({
      kind: "trimestre",
      year: 2027,
      quarter: 1,
    });
    expect(stepExpensePeriod({ kind: "ano", year: 2026 }, -1)).toEqual({ kind: "ano", year: 2025 });
  });

  it("knows when there is no later period", () => {
    expect(isCurrentOrLater({ kind: "mes", month: "2026-11" }, "2026-11-07")).toBe(true);
    expect(isCurrentOrLater({ kind: "mes", month: "2026-10" }, "2026-11-07")).toBe(false);
  });

  it("keeps the start when the kind changes", () => {
    const range = { from: "2026-10-01", to: "2026-10-31" };
    expect(periodOfKind("trimestre", range)).toEqual({ kind: "trimestre", year: 2026, quarter: 4 });
    expect(periodOfKind("ano", range)).toEqual({ kind: "ano", year: 2026 });
    expect(periodOfKind("datas", range)).toEqual({ kind: "datas", ...range });
  });

  it("lists the last 12 quarters, newest first", () => {
    const quarters = recentQuarters("2026-11-07");
    expect(quarters).toHaveLength(12);
    expect(quarters[0]).toEqual({ year: 2026, quarter: 4 });
    expect(quarters[11]).toEqual({ year: 2024, quarter: 1 });
  });

  it("allows 366 days counting both ends, and refuses a reversed range", () => {
    expect(daysInRange("2024-01-01", "2024-12-31")).toBe(366);
    expect(rangeError("2024-01-01", "2024-12-31")).toBeNull();
    expect(rangeError("2024-01-01", "2025-01-01")).toBe("Escolha um período de até um ano.");
    expect(rangeError("2026-10-02", "2026-10-01")).toBe("A data final não pode ser antes da inicial.");
  });
});

describe("comparison names", () => {
  it("names whole calendar units in words and anything else by its dates", () => {
    expect(rangeLabel({ from: "2026-09-01", to: "2026-09-30" })).toBe("setembro de 2026");
    expect(rangeLabel({ from: "2026-07-01", to: "2026-09-30" })).toBe("3º trimestre de 2026");
    expect(rangeLabel({ from: "2025-01-01", to: "2025-12-31" })).toBe("2025");
    expect(rangeLabel({ from: "2026-10-01", to: "2026-10-07" })).toBe("01/10/2026 a 07/10/2026");
    expect(rangeLabel({ from: "2026-10-01", to: "2026-10-07" }, { short: true })).toBe("01/10 a 07/10/2026");
  });
});

describe("change and share", () => {
  it("writes one decimal with the sign, and a dash on a zero base", () => {
    expect(formatChangePercent(184_320_50, 171_910_50)).toBe("+7,2%");
    expect(formatChangePercent(97, 100)).toBe("−3,0%");
    expect(formatChangePercent(100, 0)).toBe("—");
    expect(formatChangePercent(100, 100)).toBe("+0,0%");
  });

  it("writes the share of the total, without forcing 100%", () => {
    expect(formatShare(1, 3)).toBe("33,3%");
    expect(formatShare(5, 0)).toBe("—");
  });

  it("says more, less, equal or no expense before", () => {
    expect(changeSentence(110_000, 100_000, "setembro de 2026")).toBe(
      "↑ R$\u00a0100,00 a mais que setembro de 2026 (+10,0%)",
    );
    expect(changeSentence(90_000, 100_000, "outubro de 2025")).toBe("↓ R$\u00a0100,00 a menos que outubro de 2025 (−10,0%)");
    expect(changeSentence(100_000, 100_000, "setembro de 2026")).toBe("= Igual a setembro de 2026 (R$\u00a01.000,00)");
    expect(changeSentence(100_000, 0, "setembro de 2026")).toBe(
      "↑ R$\u00a01.000,00 a mais que setembro de 2026, que não teve gastos (—)",
    );
    expect(shortChangeSentence(118, 100, "setembro de 2026")).toBe("↑ 18,0% que setembro de 2026");
  });
});

describe("top lines", () => {
  it("keeps the five biggest and adds up the rest as Outras categorias", () => {
    const lines = [10, 60, 30, 20, 50, 40, 5, 0].map((paid, index) => ({ key: String(index), name: `C${index}`, paid }));
    const top = topLines(lines);
    expect(top.map((line) => line.paid)).toEqual([60, 50, 40, 30, 20, 15]);
    expect(top.at(-1)?.name).toBe("Outras categorias");
  });

  it("draws no Outras categorias with five lines or fewer", () => {
    const top = topLines([{ key: "a", name: "A", paid: 1 }]);
    expect(top).toHaveLength(1);
  });
});

describe("print amounts", () => {
  it("drops R$ but keeps the sign", () => {
    expect(formatAmount(4_188_000)).toBe("41.880,00");
    expect(formatAmount(-120_000)).toBe("−1.200,00");
    expect(formatSignedAmount(120_000)).toBe("+1.200,00");
    expect(formatSignedAmount(-120_000)).toBe("−1.200,00");
    expect(formatSignedAmount(0)).toBe("0,00");
  });
});
