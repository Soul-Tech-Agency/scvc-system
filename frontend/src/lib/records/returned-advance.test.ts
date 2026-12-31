import { describe, expect, it } from "vitest";

import { returnedAdvance } from "./returned-advance";

const bill = (title_id: string | null, title_settled_amount?: number, title_advance_amount?: number) => ({
  title_id,
  title_settled_amount,
  title_advance_amount,
});

describe("returnedAdvance", () => {
  it.each([
    ["only deducted", bill("t1", 2_000_000, 2_000_000), 2_000_000],
    ["deducted and paid", bill("t1", 4_800_000, 2_000_000), 0],
    ["only paid", bill("t1", 500_000), 0],
    ["without permission to see it", bill(null), 0],
    ["divided", { ...bill(null), allocations: [bill("t1", 300_000, 300_000), bill("t2", 200_000, 200_000)] }, 500_000],
    ["divided, with one part paid", { ...bill(null), allocations: [bill("t1", 300_000, 300_000), bill("t2", 100_000)] }, 0],
    ["with the same bill in its only part", { ...bill("t1", 300_000, 300_000), allocations: [bill("t1", 300_000, 300_000)] }, 300_000],
  ])("%s", (_, operation, expected) => {
    expect(returnedAdvance(operation)).toBe(expected);
  });
});
