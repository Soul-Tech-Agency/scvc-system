import { describe, expect, it } from "vitest";

import { SHARE_MESSAGE, costItemsBodyOf, costItemsSchema, sentRows } from "./cost-items-schema";

describe("costItemsSchema", () => {
  it("accepts whole percentages from 1 to 100 and leaves removed categories out of the body", () => {
    const parsed = costItemsSchema.parse({
      items: [
        { category_id: "a", category_name: "Lenha", share: "100" },
        { category_id: "b", category_name: null, share: "50" },
        { category_id: "c", category_name: "Energia", share: "80" },
      ],
    });
    expect(costItemsBodyOf(parsed)).toEqual([
      { category_id: "a", share: 100 },
      { category_id: "c", share: 80 },
    ]);
    expect(sentRows(parsed.items)).toEqual([0, 2]);
  });

  it.each([[null], ["0"], ["101"], [{ invalid: SHARE_MESSAGE }]])("refuses %j", (share) => {
    const result = costItemsSchema.safeParse({ items: [{ category_id: "a", category_name: "Lenha", share }] });
    expect(result.success).toBe(false);
    expect(result.error?.issues[0]).toMatchObject({ message: SHARE_MESSAGE, path: ["items", 0, "share"] });
  });
});
