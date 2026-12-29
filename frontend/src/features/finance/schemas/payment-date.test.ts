import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { intercompanyRefundSchema } from "../shared-accounts/schemas/intercompany-refund-schema";
import { cardBillPaymentSchema } from "./card-bill-schema";
import { refundSchema } from "./card-entry-schema";
import { PAYMENT_DATE_FUTURE, paymentDateSchema } from "./payment-date";

describe("paymentDateSchema", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-12-30T01:00:00Z"));
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("accepts today in Brasília and refuses the day after", () => {
    const schema = paymentDateSchema("Informe a data.");
    expect(schema.safeParse("2026-12-29").success).toBe(true);
    expect(schema.safeParse("2026-12-30").error?.issues[0]?.message).toBe("A data não pode ser depois de hoje.");
    expect(schema.safeParse("").error?.issues[0]?.message).toBe("Informe a data.");
  });

  it("limits a bill's payment and the refunds", () => {
    const date = "2026-12-30";
    const results = [
      cardBillPaymentSchema(100).safeParse({ account: "a", amount: 100, date, interest: 0, interest_category: null }),
      refundSchema(false).safeParse({ amount: 100, date, category: null }),
      intercompanyRefundSchema(100, "2026-12-01").safeParse({ amount: 100, date }),
    ];
    for (const result of results) expect(result.error?.issues.map((issue) => issue.message)).toEqual([PAYMENT_DATE_FUTURE]);
  });
});
