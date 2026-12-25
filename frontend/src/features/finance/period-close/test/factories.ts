import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { anAccount, anAccountDetail } from "@/features/finance/test/factories";

import type {
  CloseSettingsAccount,
  MonthAccount,
  MonthDetail,
  MonthSummary,
  Reconciliation,
  StatementLine,
  StatementMatch,
  SystemRow,
} from "../api/types";

export const MONTH = "2026-07";
export const ACCOUNT_ID = "0a000000-0000-4000-8000-000000000001";
export const CASH_ID = "0a000000-0000-4000-8000-000000000002";
export const SAMPLE_LINE_ID = "0c000000-0000-4000-8000-000000000001";
export const SYNTHETIC_LINE_ID = "0c000000-0000-4000-8000-000000000002";
export const FEE_TX_ID = "0d000000-0000-4000-8000-000000000001";
export const TRANSFER_TX_ID = "0d000000-0000-4000-8000-000000000002";
export const SPLIT_TX_A = "0d000000-0000-4000-8000-000000000003";
export const SPLIT_TX_B = "0d000000-0000-4000-8000-000000000004";

const SAMPLE_PATH = resolve(__dirname, "fixtures/sicredi-2026-07-single-fee.ofx");

export function sampleOfxFile(): File {
  return new File([readFileSync(SAMPLE_PATH)], "sicredi-2026-07-single-fee.ofx", { type: "application/x-ofx" });
}

export function aSampleLine(overrides: Partial<StatementLine> = {}): StatementLine {
  return {
    id: SAMPLE_LINE_ID,
    posted_on: "2026-07-27",
    amount_cents: -5200,
    memo: "CESTA DE RELACIONAMENTO-          ",
    memo_display: "CESTA DE RELACIONAMENTO",
    suggestions: [],
    suggestions_truncated: false,
    ...overrides,
  };
}

export function aSyntheticLine(overrides: Partial<StatementLine> = {}): StatementLine {
  return {
    id: SYNTHETIC_LINE_ID,
    posted_on: "2026-07-12",
    amount_cents: 120000,
    memo: "LINHA SINTETICA",
    memo_display: "LINHA SINTETICA",
    suggestions: [],
    suggestions_truncated: false,
    ...overrides,
  };
}

export function aSystemRow(overrides: Partial<SystemRow> = {}): SystemRow {
  return {
    transaction_id: FEE_TX_ID,
    occurred_on: "2026-07-27",
    amount_cents: -5200,
    origin: "manual",
    description: "Tarifa bancária",
    partner_id: null,
    partner_name: null,
    counterpart_account_id: null,
    counterpart_account_name: null,
    category_name: "Tarifas",
    title_id: null,
    ...overrides,
  };
}

export function aMatch(overrides: Partial<StatementMatch> = {}): StatementMatch {
  return {
    match_id: "0e000000-0000-4000-8000-000000000001",
    kind: "automatic",
    created_by_name: null,
    created_at: null,
    lines: [aSampleLine()],
    transactions: [aSystemRow()],
    ...overrides,
  };
}

function total(values: readonly number[]) {
  return { count: values.length, total_cents: values.reduce((sum, value) => sum + value, 0) };
}

export function aReconciliation(overrides: Partial<Reconciliation> = {}): Reconciliation {
  const base: Reconciliation = {
    account: { id: ACCOUNT_ID, name: "Sicredi Principal", kind: "bank" },
    month: MONTH,
    state: "open",
    statement_mode: "with_statement",
    statement: {
      id: "0b000000-0000-4000-8000-000000000001",
      uploaded_at: "2026-08-03T13:00:00Z",
      uploaded_by_name: "Ana",
      line_count: 1,
      period_start: "2026-07-01",
      period_end: "2026-07-31",
      balance_source: "file",
      balance_typed_by_name: null,
      retain_until: "2032-01-01",
      version: 1,
    },
    balances: { as_of: "2026-07-31", statement_cents: 39500, system_cents: 39500, difference_cents: 0 },
    matched: [],
    matched_total: total([]),
    missing_in_system: [aSampleLine()],
    missing_in_system_total: total([-5200]),
    missing_in_statement: [aSystemRow()],
    missing_in_statement_total: total([-5200]),
    close: null,
    can_close: { ok: false, reason: "period_not_reconciled", differences: 2, difference_cents: 0, month: null },
    reopen_preview: null,
    owner_count: 2,
  };
  const merged = { ...base, ...overrides };
  return {
    ...merged,
    matched_total: overrides.matched_total ?? total(merged.matched.flatMap((match) => match.lines.map((line) => line.amount_cents))),
    missing_in_system_total:
      overrides.missing_in_system_total ?? total(merged.missing_in_system.map((line) => line.amount_cents)),
    missing_in_statement_total:
      overrides.missing_in_statement_total ?? total(merged.missing_in_statement.map((row) => row.amount_cents)),
  };
}

export function aMatchedReconciliation(overrides: Partial<Reconciliation> = {}): Reconciliation {
  return aReconciliation({
    matched: [aMatch()],
    missing_in_system: [],
    missing_in_statement: [],
    can_close: { ok: true, reason: null, differences: 0, difference_cents: 0, month: null },
    ...overrides,
  });
}

export function aMonthAccount(overrides: Partial<MonthAccount> = {}): MonthAccount {
  return {
    account: { id: ACCOUNT_ID, name: "Sicredi Principal", kind: "bank", removed: false },
    statement_mode: "with_statement",
    required: true,
    first_close_month: "2026-06",
    last_closed_month: "2026-06",
    close_settings_version: 1,
    state: "open",
    statement: { uploaded_at: "2026-08-03T13:00:00Z", uploaded_by_name: "Ana" },
    balances: { as_of: "2026-07-31", statement_cents: 39500, system_cents: 39500, difference_cents: 0 },
    difference_cents: 0,
    close: null,
    can_close: { ok: true, reason: null, differences: null, difference_cents: null, month: null },
    reopen_preview: null,
    ...overrides,
  };
}

export function aClosedAccount(overrides: Partial<MonthAccount> = {}): MonthAccount {
  return aMonthAccount({
    state: "closed",
    last_closed_month: MONTH,
    close: { id: "0f000000-0000-4000-8000-000000000001", closed_at: "2026-08-03T12:00:00Z", closed_by_name: "Marco" },
    can_close: { ok: false, reason: "period_already_closed", differences: null, difference_cents: null, month: null },
    reopen_preview: { account_months: [MONTH], company_months: [] },
    ...overrides,
  });
}

export function aCashAccount(overrides: Partial<MonthAccount> = {}): MonthAccount {
  return aMonthAccount({
    account: { id: CASH_ID, name: "Caixa da balança", kind: "cash", removed: false },
    statement_mode: "without_statement",
    statement: null,
    difference_cents: null,
    ...overrides,
  });
}

export function aMonthDetail(overrides: Partial<MonthDetail> = {}): MonthDetail {
  return {
    month: MONTH,
    state: "open",
    changed_after_close: false,
    closed_at: null,
    closed_by_name: null,
    locks: { stock: false },
    marks: [],
    accounts: [aMonthAccount(), aCashAccount({ state: "closed", last_closed_month: MONTH })],
    history: [],
    owner_count: 2,
    ...overrides,
  };
}

export function aMonthSummary(overrides: Partial<MonthSummary> = {}): MonthSummary {
  return {
    month: MONTH,
    state: "open",
    changed_after_close: false,
    required_accounts: 2,
    closed_accounts: 1,
    ...overrides,
  };
}

export function aCloseSettingsAccount(overrides: Partial<CloseSettingsAccount> = {}): CloseSettingsAccount {
  return {
    ...anAccountDetail(anAccount({ id: ACCOUNT_ID, name: "Sicredi Principal", kind: "bank" })),
    ...overrides,
  };
}
