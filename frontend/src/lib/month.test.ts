import { describe, expect, it } from "vitest";

import {
  MONTH_MESSAGES,
  addMonths,
  closedMonthText,
  currentMonthInBrasilia,
  formatYearMonth,
  isYearMonth,
  maskMonth,
  monthInputText,
  parseBrazilianMonth,
  spokenMonth,
} from "./month";

describe("months (7.5)", () => {
  it("masks what is typed as mm/aaaa", () => {
    expect(maskMonth("0")).toBe("0");
    expect(maskMonth("092")).toBe("09/2");
    expect(maskMonth("09/2026")).toBe("09/2026");
    expect(maskMonth("0920261")).toBe("09/2026");
    expect(maskMonth("ab09")).toBe("09");
  });

  it("reads a full month as yyyy-MM and refuses one that does not exist", () => {
    expect(parseBrazilianMonth("09/2026")).toBe("2026-09");
    expect(parseBrazilianMonth("13/2026")).toBeNull();
    expect(parseBrazilianMonth("00/2026")).toBeNull();
    expect(parseBrazilianMonth("9/2026")).toBeNull();
    expect(isYearMonth("2026-09")).toBe(true);
    expect(isYearMonth("2026-9")).toBe(false);
  });

  it("shows a month as 09/2026 and speaks it as setembro de 2026", () => {
    expect(formatYearMonth("2026-09")).toBe("09/2026");
    expect(monthInputText("2026-09")).toBe("09/2026");
    expect(monthInputText("09/20")).toBe("09/20");
    expect(spokenMonth("2026-09")).toBe("setembro de 2026");
    expect(spokenMonth("2026-03")).toBe("março de 2026");
  });

  it("says which month is closed and who reopens it", () => {
    expect(closedMonthText("2026-09")).toBe("O mês 09/2026 está fechado. Um dono precisa reabrir o mês.");
  });

  it("moves across years", () => {
    expect(addMonths("2026-01", -1)).toBe("2025-12");
    expect(addMonths("2026-11", 3)).toBe("2027-02");
    expect(addMonths("2026-09", -5)).toBe("2026-04");
  });

  it("takes the current month in Brasília time", () => {
    expect(currentMonthInBrasilia(new Date("2026-11-01T02:00:00Z"))).toBe("2026-10");
    expect(currentMonthInBrasilia(new Date("2026-11-01T03:00:00Z"))).toBe("2026-11");
  });

  it("has the messages of the design system", () => {
    expect(MONTH_MESSAGES).toEqual({ required: "Informe o mês.", invalid: "Mês inválido. Use mm/aaaa." });
  });
});
