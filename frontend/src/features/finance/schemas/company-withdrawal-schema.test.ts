import { describe, expect, it } from "vitest";

import { PRODUCER_ID } from "../test/factories";
import { COMPANY_WITHDRAWAL_MESSAGES, companyWithdrawalAnswerSchema } from "./company-withdrawal-schema";

function issues(input: Parameters<typeof companyWithdrawalAnswerSchema.safeParse>[0]) {
  const result = companyWithdrawalAnswerSchema.safeParse(input);
  return result.success ? {} : Object.fromEntries(result.error.issues.map((issue) => [issue.path[0], issue.message]));
}

describe("companyWithdrawalAnswerSchema", () => {
  it("sends the answer with the reason trimmed and the recipient only when there is one", () => {
    const answer = { purpose: "donation", reason: "  Festa da comunidade ", recipient: PRODUCER_ID };
    expect(companyWithdrawalAnswerSchema.parse(answer)).toEqual({
      purpose: "donation",
      reason: "Festa da comunidade",
      recipient_id: PRODUCER_ID,
    });
    expect(companyWithdrawalAnswerSchema.parse({ ...answer, recipient: null }).recipient_id).toBeNull();
  });

  it("asks at once for the purpose and the reason", () => {
    expect(issues({ purpose: "", reason: "   ", recipient: null })).toEqual({
      purpose: COMPANY_WITHDRAWAL_MESSAGES.purpose,
      reason: COMPANY_WITHDRAWAL_MESSAGES.reason,
    });
  });

  it("takes 200 characters and refuses 201", () => {
    expect(issues({ purpose: "other", reason: "é".repeat(200), recipient: null })).toEqual({});
    expect(issues({ purpose: "other", reason: "é".repeat(201), recipient: null })).toEqual({
      reason: COMPANY_WITHDRAWAL_MESSAGES.tooLong,
    });
  });
});
