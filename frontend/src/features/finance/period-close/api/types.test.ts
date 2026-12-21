import { describe, expect, it } from "vitest";

import { accountStateOf, closeAccountKindOf, monthStateOf, statementModeOf } from "./types";

describe("narrowing the contract's string fields", () => {
  it("keeps the known values", () => {
    expect(statementModeOf("without_statement")).toBe("without_statement");
    expect(accountStateOf("reconciled")).toBe("reconciled");
    expect(monthStateOf("reopened")).toBe("reopened");
    expect(closeAccountKindOf("card")).toBe("card");
  });

  it("falls back for an unknown value", () => {
    expect(statementModeOf("x")).toBe("with_statement");
    expect(accountStateOf("x")).toBe("open");
    expect(monthStateOf("x")).toBe("open");
    expect(closeAccountKindOf("x")).toBe("cash");
  });
});
