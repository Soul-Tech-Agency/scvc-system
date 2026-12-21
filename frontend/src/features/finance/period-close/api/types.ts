import type { components } from "@/lib/api/schema";

export type StatementMode = "with_statement" | "without_statement";
export type AccountState = "open" | "reconciled" | "closed" | "reopened";

const STATEMENT_MODES: readonly StatementMode[] = ["with_statement", "without_statement"];
const ACCOUNT_STATES: readonly AccountState[] = ["open", "reconciled", "closed", "reopened"];

export function statementModeOf(value: string): StatementMode {
  return STATEMENT_MODES.find((mode) => mode === value) ?? "with_statement";
}

export function accountStateOf(value: string): AccountState {
  return ACCOUNT_STATES.find((state) => state === value) ?? "open";
}
export type MonthState = "open" | "closed" | "reopened";
export type CloseAccountKind = "bank" | "cash" | "card";

type Schemas = components["schemas"];

export type StatementLine = Schemas["StatementLineData"];

export type SystemOrigin = "manual" | "settlement" | "transfer" | "intercompany";

export type SystemRow = Schemas["SystemRowData"];

export type StatementMatch = Schemas["StatementMatchData"];

export type ListTotal = Schemas["ListTotalData"];

export type BalanceSource = "file" | "typed";

export type StatementSummary = Schemas["ReconciliationStatementData"];

export type AccountPeriodClose = Schemas["AccountPeriodCloseData"];

export type CloseRefusal =
  | "period_not_reconciled"
  | "statement_missing"
  | "statement_balance_missing"
  | "period_close_order"
  | "first_close_month_missing"
  | "period_not_ended"
  | "period_already_closed";

export type CanClose = Schemas["CanCloseData"];

export type Balances = Schemas["BalancesData"];

export type ReopenedMonths = Schemas["ReopenedMonthsData"];

export type LiveClose = { id: string; closed_at: string; closed_by_name: string | null };

export type Reconciliation = Schemas["StatementReconciliationData"];

export type DroppedMatch = Schemas["DroppedMatchData"];

export type StatementUploadResult = Schemas["StatementUploadBody"];

export type ErrorDetail = Schemas["ErrorDetail"];

export type PeriodScope = Schemas["PeriodScope"];

export type MonthSummary = {
  month: string;
  state: MonthState;
  changed_after_close: boolean;
  required_accounts: number;
  closed_accounts: number;
};

export type MonthMark = {
  kind: "sefaz_cancellation";
  invoice_id: string;
  invoice_number: number | null;
  occurred_at: string;
};

export type MonthAccount = {
  account: { id: string; name: string; kind: CloseAccountKind; removed: boolean };
  statement_mode: StatementMode;
  required: boolean;
  first_close_month: string | null;
  last_closed_month: string | null;
  close_settings_version: number;
  state: AccountState;
  statement: { uploaded_at: string; uploaded_by_name: string | null } | null;
  balances: Balances;
  difference_cents: number | null;
  close: LiveClose | null;
  can_close: CanClose | null;
  reopen_preview: ReopenedMonths | null;
};

export type HistoryKind =
  | "account_closed"
  | "account_reopened"
  | "month_closed"
  | "month_reopened"
  | "changed_after_close";

export type HistoryEntry = {
  kind: HistoryKind;
  at: string;
  by_name: string | null;
  account_name: string | null;
  reason: string | null;
  invoice_number: number | null;
};

export type MonthDetail = {
  month: string;
  state: MonthState;
  changed_after_close: boolean;
  closed_at: string | null;
  closed_by_name: string | null;
  locks: { stock: boolean };
  marks: MonthMark[];
  accounts: MonthAccount[];
  history: HistoryEntry[];
  owner_count: number;
};

export type CloseSettingsAccount = Schemas["AccountCloseSettingsData"];

export type CloseSettingsBody = Schemas["UpdateCloseSettingsBody"];

export type CloseAccountBody = Schemas["CloseAccountPeriodBody"];
