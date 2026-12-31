import { describe, expect, it } from "vitest";

import { voidNumbersSchema, VOID_MESSAGES } from "./void-numbers-schema";

const REASON = "Número pulado por falha na emissão";

const problems = (values: Partial<Record<"first_number" | "last_number" | "reason", string>>) =>
  voidNumbersSchema
    .safeParse({ first_number: "14", last_number: "15", reason: REASON, ...values })
    .error?.issues.map(({ path, message }) => [path.join("."), message]);

describe("voidNumbersSchema", () => {
  it("takes a range and a reason of 15 to 255 characters after trimming", () => {
    expect(
      voidNumbersSchema.parse({ first_number: "14", last_number: "014", reason: ` ${"é".repeat(255)} ` }),
    ).toEqual({ first_number: 14, last_number: 14, reason: "é".repeat(255) });
    expect(problems({ reason: "a".repeat(15) })).toBeUndefined();
  });

  it.each(["", "0", "1000000000", "1,5"])("refuses the number %j", (number) => {
    expect(problems({ first_number: number })).toEqual([["first_number", VOID_MESSAGES.number]]);
  });

  it("refuses a last number below the first", () => {
    expect(problems({ last_number: "13" })).toEqual([["last_number", VOID_MESSAGES.order]]);
  });

  it.each([
    ["a".repeat(14), VOID_MESSAGES.reason],
    ["a".repeat(256), VOID_MESSAGES.reason],
    ["Número pulado\npor falha na emissão", VOID_MESSAGES.control],
    [`${REASON} –`, "O motivo tem um caractere que a SEFAZ não aceita: –. Troque ou apague."],
  ])("refuses the reason %j", (reason, message) => {
    expect(problems({ reason })).toEqual([["reason", message]]);
  });
});
