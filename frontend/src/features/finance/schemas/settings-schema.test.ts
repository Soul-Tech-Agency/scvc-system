import { describe, expect, it } from "vitest";

import { TERMS_MESSAGES, termsFormSchema } from "./settings-schema";

describe("termsFormSchema", () => {
  it("accepts 0, 365, and empty as the bounds and the cleared term", () => {
    expect(termsFormSchema.parse({ buyer: "0", producer: "365", shortfall: "5" })).toEqual({ buyer: 0, producer: 365, shortfall: 5 });
    expect(termsFormSchema.parse({ buyer: " ", producer: "", shortfall: "" })).toEqual({ buyer: null, producer: null, shortfall: null });
  });

  it("refuses 366, a negative, and a decimal", () => {
    for (const value of ["366", "-1", "2.5", "1000"]) {
      const result = termsFormSchema.safeParse({ buyer: value, producer: "", shortfall: "" });
      expect(result.success).toBe(false);
      expect(result.error?.issues[0]?.message).toBe(TERMS_MESSAGES.term);
    }
  });
});
