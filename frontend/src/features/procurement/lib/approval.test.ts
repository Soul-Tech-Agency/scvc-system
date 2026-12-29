import { describe, expect, it } from "vitest";

import { freePurchase, needsApproval, requestNeedsApproval, rulesFor, skippedApprovalFrom } from "./approval";

const from = (approval_from: number | null) => ({ approval_required: true, approval_from });

describe("which purchases need approval", () => {
  it.each([
    [from(43000), 42999, false],
    [from(43000), 43000, true],
    [from(43000), 43001, true],
    [from(43000), null, true],
    [from(null), 1, true],
    [{ approval_required: true }, 1, true],
    [{ approval_required: false, approval_from: 43000 }, 43000, false],
    [undefined, 43000, undefined],
  ])("%o with a purchase of %s answers %s", (settings, amount, expected) => {
    expect(needsApproval(settings, amount)).toBe(expected);
  });

  it("compares the chosen value, or the cheapest quote before a choice", () => {
    const choice = { amount: 50000 } as NonNullable<Parameters<typeof requestNeedsApproval>[1]["choice"]>;
    expect(requestNeedsApproval(from(43000), { choice, lowest_total: 41000 })).toBe(true);
    expect(requestNeedsApproval(from(43000), { choice: null, lowest_total: 41000 })).toBe(false);
    expect(requestNeedsApproval(from(43000), { choice: null, lowest_total: null })).toBe(true);
  });

  it("names the purchase without a quote by the rule", () => {
    expect(freePurchase({ approval_required: false, approval_from: 43000 })).toEqual({
      face: "buy-free",
      label: "Marcar compra sem cotação",
      approvalFrom: null,
    });
    expect(freePurchase(from(null)).face).toBe("choose-free");
    expect(freePurchase(from(43000))).toEqual({ face: "buy-free", label: "Compra sem cotação", approvalFrom: 43000 });
  });
});

describe("after a refusal, and after a purchase without approval", () => {
  const rules = { approval_required: true, approval_from: 50_000 };

  it("asks approval whatever the value once refused, only while approval is on", () => {
    expect(needsApproval(rulesFor(rules, { approval_refused: true }), 100)).toBe(true);
    expect(needsApproval(rulesFor({ ...rules, approval_required: false }, { approval_refused: true }), 100)).toBe(false);
    expect(needsApproval(rulesFor(rules, { approval_refused: false }), 100)).toBe(false);
  });

  it("gives the limit only for a bought request without approval", () => {
    const choice = { amount: 100 } as never;
    expect(skippedApprovalFrom(rules, { status: "bought", choice, approval: null })).toBe(50_000);
    expect(skippedApprovalFrom(rules, { status: "bought", choice, approval: {} as never })).toBeNull();
    expect(skippedApprovalFrom(rules, { status: "bought", choice: null, approval: null })).toBeNull();
  });
});
