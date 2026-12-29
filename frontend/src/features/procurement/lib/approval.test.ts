import { describe, expect, it } from "vitest";

import { freePurchase, needsApproval, requestNeedsApproval } from "./approval";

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
