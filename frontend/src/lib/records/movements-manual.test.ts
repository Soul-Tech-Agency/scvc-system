import { describe, expect, it } from "vitest";

import { aMovement } from "@/test/factories";

import { manualReversal, reversibleRecord } from "./movements";

const manual = aMovement({ origin: "manual", origin_id: null, transfer_purpose: null });

describe("manualReversal", () => {
  it.each(["exit", "loss", "adjustment"] as const)("is %s for a manual %s not reversed yet", (kind) => {
    expect(manualReversal({ ...manual, kind })).toBe(kind);
  });

  it("is null for a manual entry and a manual transfer, a Correção included", () => {
    expect(manualReversal({ ...manual, kind: "entry" })).toBeNull();
    expect(manualReversal({ ...manual, kind: "transfer" })).toBeNull();
  });

  it("is null for a reversed movement, a reversal, and the other origins", () => {
    expect(manualReversal({ ...manual, kind: "exit", reversed_by_id: "r1" })).toBeNull();
    expect(manualReversal({ ...manual, kind: "exit", origin: "reversal" })).toBeNull();
    for (const origin of ["ticket", "field_application", "harvest_closing", "purchase", "input_purchase"] as const) {
      expect(manualReversal({ ...manual, kind: "exit", origin })).toBeNull();
    }
  });

  it("never reaches the finance-only predicate", () => {
    for (const kind of ["exit", "loss", "adjustment"] as const) {
      expect(reversibleRecord({ ...manual, kind })).toBeNull();
    }
  });
});
