import { describe, expect, it } from "vitest";

import { ApiError } from "@/lib/api/api-error";

import {
  errorMonth,
  lineCannotBePosted,
  lockMonthLink,
  notReconciledText,
  openAccountsOf,
  periodLockOf,
} from "./errors";

const OPEN_ID = "0a000000-0000-4000-8000-000000000002";

function refusal(code: string, details: Record<string, unknown> = {}) {
  return new ApiError({ status: 422, code, message: "Texto da API.", details });
}

describe("period close error details", () => {
  it("reads scope, month and account of a period_closed refusal", () => {
    expect(periodLockOf(refusal("period_closed", { scope: "account", month: "2026-06", account_id: "a1" }))).toEqual({
      message: "Texto da API.",
      scope: "account",
      month: "2026-06",
      accountId: "a1",
    });
    expect(periodLockOf(refusal("period_closed"))).toEqual({
      message: "Texto da API.",
      scope: null,
      month: null,
      accountId: null,
    });
    for (const month of ["../x", "2026-6"]) {
      expect(periodLockOf(refusal("period_closed", { scope: "month", month }))?.month).toBeNull();
      expect(lockMonthLink(periodLockOf(refusal("period_closed", { scope: "month", month }))!)).toBeNull();
    }
    expect(periodLockOf(refusal("conflict"))).toBeNull();
    expect(periodLockOf(new Error("x"))).toBeNull();
  });

  it("tells the refusals that end the line's window from the ones that keep it open", () => {
    for (const code of ["period_closed", "already_matched", "statement_line_gone"]) {
      expect(lineCannotBePosted(refusal(code))).toBe(true);
    }
    for (const code of ["line_already_posted", "not_found", "conflict", "invalid"]) {
      expect(lineCannotBePosted(refusal(code))).toBe(false);
    }
    expect(lineCannotBePosted(new Error("x"))).toBe(false);
  });

  it("links only account and month scopes", () => {
    expect(lockMonthLink({ message: "", scope: "month", month: "2026-06", accountId: null })).toBe("2026-06");
    expect(lockMonthLink({ message: "", scope: "intercompany", month: "2026-06", accountId: null })).toBeNull();
    expect(lockMonthLink({ message: "", scope: null, month: "2026-06", accountId: null })).toBeNull();
  });

  it("reads the month of period_close_order and statement_incomplete_period", () => {
    expect(errorMonth(refusal("period_close_order", { month: "2026-05" }), "period_close_order")).toBe("2026-05");
    expect(errorMonth(refusal("statement_incomplete_period", { month: "2026-07" }), "statement_incomplete_period")).toBe("2026-07");
    expect(errorMonth(refusal("period_close_order"), "period_close_order")).toBeNull();
    expect(errorMonth(refusal("period_close_order", { month: "../x" }), "period_close_order")).toBeNull();
    expect(errorMonth(refusal("period_close_order", { month: "2026-6" }), "period_close_order")).toBeNull();
    expect(errorMonth(refusal("conflict", { month: "2026-05" }), "period_close_order")).toBeNull();
  });

  it("turns period_not_reconciled details into the screen's reason", () => {
    expect(notReconciledText(refusal("period_not_reconciled", { differences: 1, difference_cents: 0 }))).toBe(
      "Ainda há 1 diferença.",
    );
    expect(notReconciledText(refusal("period_not_reconciled", { differences: 0, difference_cents: -4700 }))).toBe(
      "O saldo do sistema difere do extrato em R$ 47,00.",
    );
    expect(notReconciledText(refusal("period_not_reconciled"))).toBeNull();
    expect(notReconciledText(refusal("period_close_order", { differences: 2 }))).toBeNull();
  });

  it("reads the open accounts of a month_accounts_open refusal and drops malformed items", () => {
    expect(
      openAccountsOf(
        refusal("month_accounts_open", {
          open_accounts: [
            { id: OPEN_ID, name: "Caixa" },
            { id: "", name: "x" },
            { id: "../x", name: "Caminho" },
            { id: "a1", name: "Curto" },
            { id: OPEN_ID, name: "   " },
            { name: "sem id" },
            "a2",
          ],
        }),
      ),
    ).toEqual([{ id: OPEN_ID, name: "Caixa" }]);
    expect(openAccountsOf(refusal("month_accounts_open"))).toEqual([]);
    expect(openAccountsOf(refusal("conflict", { open_accounts: [{ id: OPEN_ID, name: "Caixa" }] }))).toEqual([]);
  });
});
