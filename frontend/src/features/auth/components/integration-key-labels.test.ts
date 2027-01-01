import { describe, expect, it } from "vitest";

import { payPermissions } from "./integration-key-labels";

describe("payPermissions", () => {
  it.each([
    "transaction:read",
    "transaction:update",
    "transaction:delete",
    "settlement:read",
    "settlement:delete",
    "title:update",
    "title:delete",
    "change_record:read",
    "employee_payment:delete",
    "employee_payment:read",
    "payroll:read",
  ])("finds %s only on a key without Contas a pagar", (code) => {
    expect(payPermissions(["partner:read", code])).toEqual([code]);
    expect(payPermissions(["title:read", code])).toEqual([]);
    expect(payPermissions(["title_without_salary:read", code])).toEqual([]);
  });

  it("leaves out what never answers one person's pay", () => {
    expect(
      payPermissions(["title:create", "settlement:create", "settlement:update", "transaction:create", "finance_report:read", "payroll_summary:read"]),
    ).toEqual([]);
  });
});
