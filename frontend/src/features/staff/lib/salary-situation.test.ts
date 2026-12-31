import { describe, expect, it } from "vitest";

import { aLaunch } from "../test/salary-helpers";
import { situationOf } from "./salary";

const TODAY = "2026-10-05";

describe("the situation of a launch being canceled", () => {
  it("waits for the reopen while a closed month holds the cancellation", () => {
    const held = aLaunch({ status: "canceling", failure_code: "period_closed", cancel_reason: "terminated" });
    expect(situationOf(held, TODAY)).toEqual({ kind: "awaiting_reopen" });
  });

  it("is canceled when no closed month holds it or the payment is already canceled", () => {
    const leaving = aLaunch({ status: "canceling", cancel_reason: "terminated" });
    expect(situationOf(leaving, TODAY).kind).toBe("canceled");
    expect(situationOf({ ...leaving, failure_code: "period_closed", payment_status: "canceled" }, TODAY).kind).toBe("canceled");
  });
});
