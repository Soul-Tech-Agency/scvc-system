import { describe, expect, it } from "vitest";

import {
  NOT_CHARGED_MESSAGES,
  characterCount,
  missingCharacters,
  notChargedSchema,
  oneParagraph,
  reverseNotChargedSchema,
} from "./not-charged-schema";

const schema = notChargedSchema({ openAmount: 140_500, today: "2026-12-15" });
const REASON = "Combinado com o dono.";

function issues(input: Parameters<typeof schema.safeParse>[0]) {
  const result = schema.safeParse(input);
  return result.success ? {} : Object.fromEntries(result.error.issues.map((issue) => [issue.path[0], issue.message]));
}

describe("notChargedSchema", () => {
  it("accepts a valid amount, date and reason, trimming the reason", () => {
    expect(schema.parse({ amount: 140_500, date: "2026-12-15", reason: `  ${REASON}  ` })).toEqual({
      amount: 140_500,
      settled_on: "2026-12-15",
      reason: REASON,
    });
  });

  it("asks for each field when empty", () => {
    expect(issues({ amount: null, date: "", reason: "" })).toEqual({
      amount: NOT_CHARGED_MESSAGES.amount,
      date: NOT_CHARGED_MESSAGES.date,
      reason: NOT_CHARGED_MESSAGES.reason,
    });
  });

  it("refuses zero, an amount above the open one, a bad or future date and a short reason", () => {
    expect(issues({ amount: 0, date: "31/02", reason: "curto      " })).toEqual({
      amount: NOT_CHARGED_MESSAGES.positive,
      date: NOT_CHARGED_MESSAGES.dateInvalid,
      reason: NOT_CHARGED_MESSAGES.reason,
    });
    expect(issues({ amount: 140_501, date: "2026-12-16", reason: REASON })).toEqual({
      amount: NOT_CHARGED_MESSAGES.exceeds,
      date: NOT_CHARGED_MESSAGES.future,
    });
  });

  it("counts characters, not UTF-16 units", () => {
    expect(issues({ amount: 1, date: "2026-12-01", reason: "👍".repeat(10) })).toEqual({});
    expect(issues({ amount: 1, date: "2026-12-01", reason: "👍".repeat(201) })).toEqual({
      reason: NOT_CHARGED_MESSAGES.tooLong,
    });
  });

  it("refuses a reason above 200 characters", () => {
    expect(issues({ amount: 1, date: "2026-12-01", reason: "a".repeat(201) })).toEqual({
      reason: NOT_CHARGED_MESSAGES.tooLong,
    });
  });
});

describe("reverseNotChargedSchema", () => {
  it("asks for the reversal reason with at least 10 characters", () => {
    const result = reverseNotChargedSchema.safeParse({ reason: "  errado  " });
    expect(result.success).toBe(false);
    expect(result.error?.issues[0]?.message).toBe(NOT_CHARGED_MESSAGES.reverseReason);
    expect(reverseNotChargedSchema.parse({ reason: " Lançado na conta errada. " })).toEqual({
      reason: "Lançado na conta errada.",
    });
  });
});

describe("reason helpers", () => {
  it("keeps one paragraph and counts what is missing", () => {
    expect(oneParagraph("linha um\r\nlinha dois\nfim")).toBe("linha um linha dois fim");
    expect(missingCharacters("")).toBeNull();
    expect(missingCharacters("abc")).toBe("Faltam 7 caracteres.");
    expect(missingCharacters("123456789")).toBe("Falta 1 caractere.");
    expect(missingCharacters("1234567890")).toBeNull();
    expect(characterCount("👍👍")).toBe(2);
    expect(missingCharacters("👍👍👍👍👍👍👍👍👍")).toBe("Falta 1 caractere.");
  });
});
