import { describe, expect, it } from "vitest";

import { daysIssue, parseHalfDays } from "../schemas/employee-payment-schema";
import { buildPaymentSummary, monthsBetween } from "./employee-payment-summary";
import { daysText, paymentTitleDescription, perDayAmount } from "./employee-payments";

describe("employee payments", () => {
  it("writes days in halves, with the singular up to one day", () => {
    expect(daysText(4.5)).toBe("4,5 dias");
    expect(daysText(1)).toBe("1 dia");
    expect(daysText(0.5)).toBe("0,5 dia");
    expect(daysText(0)).toBe("0 dias");
    expect(daysText(22)).toBe("22 dias");
  });

  it("divides the amount by the days in integer math, rounding half up", () => {
    expect(perDayAmount(45_000, 9)).toBe(10_000);
    expect(perDayAmount(10_000, 6)).toBe(3_333);
    expect(perDayAmount(5, 2)).toBe(5);
    expect(perDayAmount(1, 4)).toBe(1);
  });

  it("describes the conta as the backend does", () => {
    expect(paymentTitleDescription("salary", "2026-09", null)).toBe("Salário 09/2026");
    expect(paymentTitleDescription("daily_wage", "2026-09", 4.5)).toBe("Diárias 09/2026 (4,5 dias)");
    expect(paymentTitleDescription("other", "2026-09", null)).toBe("Pagamento 09/2026");
  });

  it("accepts whole and half days only, from 0,5 to 31", () => {
    expect(parseHalfDays("4,5")).toBe(9);
    expect(parseHalfDays("4")).toBe(8);
    expect(parseHalfDays("4,3")).toBeNull();
    expect(daysIssue("")).toBe("Informe os dias pagos.");
    expect(daysIssue("4,3")).toBe("Use dias inteiros ou meios dias, como 4 ou 4,5.");
    expect(daysIssue("31,5")).toBe("Use de 0,5 a 31 dias.");
    expect(daysIssue("0")).toBe("Use de 0,5 a 31 dias.");
  });

  it("lists the months of a range across a year", () => {
    expect(monthsBetween("2025-11", "2026-02")).toEqual(["2025-11", "2025-12", "2026-01", "2026-02"]);
  });

  it("ignores months outside the range", () => {
    const summary = buildPaymentSummary(
      [{ employee_id: "e", employee_name: "E", month: "2026-01", total: 100, by_kind: { salary: 100 }, days: 0 }],
      "2026-02",
      "2026-03",
    );
    expect(summary.monthTotals.total.amount).toBe(0);
  });
});
