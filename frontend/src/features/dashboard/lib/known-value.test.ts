import { describe, expect, it } from "vitest";

import type { CardValue } from "../api/types";
import { aValue, UNKNOWN_VALUES } from "../test/dashboard-factories";
import { isKnownValue } from "./known-value";

const NOTHING = { value: null, unit: null };
const HARVEST = { id: "h", name: "Soja 2026/27", crop: "soybean" };

describe("isKnownValue", () => {
  it.each<[string, Partial<CardValue>]>([
    ["a number", {}],
    ["a negative count", { value: "-3", unit: "count" }],
    ["a line for each harvest", { ...NOTHING, harvests: [HARVEST], lines: [{ harvest: HARVEST, value: "1.00", unit: "sc" }] }],
    ["mixed units", { unit: "none", warnings: [{ code: "mixed_units", units: ["brl", "sc"] }] }],
    ["the payroll left out", { warnings: [{ code: "payroll_hidden", units: [] }] }],
    ["contracts by value left out", { warnings: [{ code: "contracts_by_value_left_out", units: [] }] }],
    ["a state without a value", { ...NOTHING, state: "no_permission" }],
    ["a reason", { ...NOTHING, state: "failed", reason: { code: "deadline" } }],
    ["a card with bills", { ...NOTHING, state: "unavailable", reason: { code: "card_has_bills" } }],
  ])("knows an answer with %s", (_, change) => {
    expect(isKnownValue(aValue(change))).toBe(true);
  });

  it.each(UNKNOWN_VALUES)("does not know an answer with %s", (_, change) => {
    expect(isKnownValue({ ...aValue(), ...change } as CardValue)).toBe(false);
  });
});
