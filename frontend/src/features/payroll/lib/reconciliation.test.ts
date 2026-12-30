import { describe, expect, it } from "vitest";

import { NET_LINE_NAME, linesForNet, situationOf, type ReconciliationRow } from "./reconciliation";

const line = (name: string, kind: "add" | "deduct", amount: number, repeating = false) => ({
  name,
  kind,
  amount,
  notes: null,
  repeating,
  rate: null,
});
const payment = (amount: number, paid = 0) => ({ id: "p1", amount, paid, due_on: "2026-11-07", reference_month: "2026-10-01" });
const row = (net: number, payments: ReturnType<typeof payment>[]) =>
  ({ net, payments, difference: net - payments.reduce((total, item) => total + item.amount, 0) }) as ReconciliationRow;

describe("linesForNet", () => {
  it("adds one line with what is missing and keeps the typed ones", () => {
    expect(linesForNet([line("Hora extra", "add", 10_000)], 250_000, 235_000)).toEqual([
      { name: "Hora extra", kind: "add", amount: 10_000, notes: null },
      { name: NET_LINE_NAME, kind: "deduct", amount: 15_000, notes: null },
    ]);
  });

  it("leaves the repeating lines out, since they stay by themselves", () => {
    expect(linesForNet([line("INSS", "deduct", 25_000, true)], 225_000, 230_000)).toEqual([
      { name: NET_LINE_NAME, kind: "add", amount: 5_000, notes: null },
    ]);
  });

  it("replaces the earlier adjustment, and drops it when nothing is left to adjust", () => {
    const earlier = [line(NET_LINE_NAME, "deduct", 15_000)];
    expect(linesForNet(earlier, 235_000, 240_000)).toEqual([
      { name: NET_LINE_NAME, kind: "deduct", amount: 10_000, notes: null },
    ]);
    expect(linesForNet(earlier, 235_000, 250_000)).toEqual([]);
  });
});

describe("situationOf", () => {
  it("matches a net of 2.350 with a payable of 2.350, the advance already out of it", () => {
    expect(situationOf(row(235_000, [payment(235_000)]))).toBe("matches");
  });

  it("only offers the change on one salary with no payment", () => {
    expect(situationOf(row(270_000, [payment(300_000)]))).toBe("differs");
    expect(situationOf(row(270_000, [payment(300_000, 100)]))).toBe("paid");
    expect(situationOf(row(270_000, [payment(100_000), payment(100_000)]))).toBe("several");
    expect(situationOf(row(270_000, []))).toBe("not_launched");
    expect(situationOf(row(0, [payment(100_000)]))).toBe("nothing_to_pay");
  });
});
