export type StatementMode = "with_statement" | "without_statement";
export type AccountState = "open" | "reconciled" | "closed" | "reopened";
export type MonthState = "open" | "closed" | "reopened";
export type CloseAccountKind = "bank" | "cash" | "card";

export type StatementLine = {
  id: string;
  posted_on: string;
  amount_cents: number;
  memo: string;
  memo_display: string;
  suggestions: string[];
  suggestions_truncated: boolean;
};

export type SystemOrigin = "manual" | "settlement" | "transfer" | "intercompany";

export type SystemRow = {
  transaction_id: string;
  occurred_on: string;
  amount_cents: number;
  origin: SystemOrigin;
  description: string;
  partner_name: string | null;
  counterpart_account_id: string | null;
  counterpart_account_name: string | null;
  category_name: string | null;
  title_id: string | null;
};

export type StatementMatch = {
  match_id: string;
  kind: "automatic" | "manual";
  created_by_name: string | null;
  created_at: string | null;
  lines: StatementLine[];
  transactions: SystemRow[];
};

export type ListTotal = { count: number; total_cents: number };

export type BalanceSource = "file" | "typed";

export type StatementSummary = {
  id: string;
  uploaded_at: string;
  uploaded_by_name: string | null;
  line_count: number;
  period_start: string;
  period_end: string;
  balance_source: BalanceSource | null;
  balance_typed_by_name: string | null;
  retain_until: string;
  version: number;
};

export type AccountPeriodClose = {
  id: string;
  account_id: string;
  month: string;
  closed_at: string;
  closed_by_name: string | null;
  system_balance_cents: number;
  compared_balance_cents: number;
  compared_source: "ledger" | "typed" | "counted";
  month_closed: boolean;
};

export type CloseRefusal =
  | "period_not_reconciled"
  | "statement_missing"
  | "statement_balance_missing"
  | "period_close_order"
  | "first_close_month_missing"
  | "period_not_ended"
  | "period_already_closed";

export type CanClose = {
  ok: boolean;
  reason: CloseRefusal | null;
  differences: number | null;
  difference_cents: number | null;
  month: string | null;
};

export type Balances = {
  as_of: string;
  statement_cents: number | null;
  system_cents: number;
  difference_cents: number | null;
};

export type ReopenedMonths = { account_months: string[]; company_months: string[] };

export type LiveClose = { id: string; closed_at: string; closed_by_name: string | null };

export type Reconciliation = {
  account: { id: string; name: string; kind: CloseAccountKind };
  month: string;
  state: AccountState;
  statement_mode: StatementMode;
  statement: StatementSummary | null;
  balances: Balances;
  matched: StatementMatch[];
  matched_total: ListTotal;
  missing_in_system: StatementLine[];
  missing_in_system_total: ListTotal;
  missing_in_statement: SystemRow[];
  missing_in_statement_total: ListTotal;
  close: AccountPeriodClose | null;
  can_close: CanClose;
  reopen_preview: ReopenedMonths | null;
  owner_count: number;
};

export type DroppedMatch = { match_id: string; posted_on: string; total_cents: number; line_count: number };

export type StatementUploadResult = {
  data: Reconciliation | null;
  replaced: boolean;
  lines_read: number;
  auto_matched: number;
  dropped_matches: DroppedMatch[];
  duplicates: number;
};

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

export type CloseSettingsAccount = {
  id: string;
  name: string;
  kind: CloseAccountKind;
  statement_mode: StatementMode;
  first_close_month: string | null;
  last_closed_month: string | null;
  close_settings_version: number;
};

export type CloseSettingsBody = {
  statement_mode?: StatementMode;
  first_close_month?: string;
  version: number;
};

export type CloseAccountBody = { month: string; counted_balance_cents?: number };
