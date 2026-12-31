import { describe, expect, it } from "vitest";

import { proportionalNoteText, proportionalSalary, workedDaysText } from "./salary";

const nb = (text: string) => text.replace(/R\$ /g, "R$\u00a0");

describe("the proportional admission month", () => {
  it("pays the days worked over the days of the month, half up to the cent", () => {
    expect(proportionalSalary(300_000, "2026-11", 11)).toBe(110_000);
    expect(proportionalSalary(45, "2026-11", 1)).toBe(2);
    expect(proportionalSalary(44, "2026-11", 1)).toBe(1);
    expect(proportionalSalary(1, "2026-11", 1)).toBe(1);
  });

  it("shows the days and the calculation, and nothing on a full month", () => {
    const months = [
      { reference_month: "2026-11", worked_days: 11 },
      { reference_month: "2026-12", worked_days: null },
    ];
    expect(proportionalNoteText(months, 300_000)).toBe(
      nb("O salário de 11/2026, mês da admissão, é proporcional a 11 de 30 dias: R$ 3.000,00 × 11 ÷ 30 = R$ 1.100,00."),
    );
    expect(proportionalNoteText(months, null)).toBe("O salário de 11/2026, mês da admissão, é proporcional a 11 de 30 dias.");
    expect(proportionalNoteText([{ reference_month: "2026-12" }], 300_000)).toBeNull();
    expect(workedDaysText({ reference_month: "2028-02", worked_days: 10 })).toBe("10 de 29 dias");
  });
});
