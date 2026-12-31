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

const MONTH_STATES: readonly MonthState[] = ["open", "closed", "reopened"];
const ACCOUNT_KINDS: readonly CloseAccountKind[] = ["bank", "cash", "card"];

export function monthStateOf(value: string): MonthState {
  return MONTH_STATES.find((state) => state === value) ?? "open";
}

export function closeAccountKindOf(value: string): CloseAccountKind {
  return ACCOUNT_KINDS.find((kind) => kind === value) ?? "cash";
}
export type MonthState = "open" | "closed" | "reopened";
export type CloseAccountKind = "bank" | "cash" | "card";

type Schemas = components["schemas"];

export type BillToClose = Schemas["CardBillToCloseData"];

export type StatementLine = Schemas["StatementLineData"];

export type SystemOrigin = "manual" | "settlement" | "transfer" | "intercompany" | "card_bill" | "card_refund" | "credit_return";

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

export type LiveClose = Schemas["LiveCloseData"];

export type Reconciliation = Schemas["StatementReconciliationData"];

export type PostStatementLineBody = Schemas["PostStatementLineBody"];

export type DroppedMatch = Schemas["DroppedMatchData"];

export type StatementUploadResult = Schemas["StatementUploadBody"];

export type ErrorDetail = Schemas["ErrorDetail"];

export type PeriodScope = Schemas["PeriodScope"];

export type MonthSummary = Schemas["MonthSummaryData"];

export type MonthMark = Schemas["MonthMarkData"];

export type MonthAccount = Schemas["MonthAccountData"];

export type HistoryKind =
  | "account_closed"
  | "account_reopened"
  | "month_closed"
  | "month_reopened"
  | "changed_after_close";

export type HistoryEntry = Schemas["MonthHistoryData"];

export type MonthDetail = Schemas["MonthDetailData"];

export type CloseSettingsAccount = Schemas["AccountCloseSettingsData"];

export type CloseSettingsBody = Schemas["UpdateCloseSettingsBody"];

export type CloseAccountBody = Schemas["CloseAccountPeriodBody"];
