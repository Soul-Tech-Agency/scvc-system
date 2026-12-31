import { invoke } from "@tauri-apps/api/core";

export type Variant = "success" | "info" | "warning" | "destructive" | "neutral";
export type CardAction = "pause" | "resume" | "try_now" | "open_settings";
export type TrayState =
  | "stopped"
  | "not_configured"
  | "paused"
  | "attention"
  | "sending"
  | "all_clear";

export interface Card {
  variant: Variant;
  title: string;
  sentence: string;
  action: CardAction | null;
  alert: boolean;
}

export interface Counters {
  waiting: number;
  with_error: number;
  incomplete: number;
  ignored: number;
  held: number;
  cancelled: number;
}

export interface AppStatus {
  tray: TrayState;
  header: string;
  configured: boolean;
  paused: boolean;
  card: Card;
  notice: string | null;
  last_sent: string;
  last_read: string;
  counters: Counters;
  backlog: string | null;
  clock_wrong: string | null;
  removal_notices: string[];
  recreated: string | null;
  expiring: string | null;
  closing_overdue: string | null;
  version: string;
  update_ready: string | null;
  update_error: string | null;
  quit_text: string;
}

export type ListName = "errors" | "held" | "sent" | "ignored";

export interface RowView {
  external_id: string;
  code: string;
  title: string;
  detail: string | null;
  text: string | null;
  next_try: string | null;
  corrected: boolean;
  can_resend: boolean;
  copy: string | null;
}

export interface ListView {
  rows: RowView[];
  total: number;
  more: boolean;
}

export type DbAuth = "sql" | "windows";

export interface SetupView {
  configured: boolean;
  api_url: string;
  key_saved: boolean;
  scale_id: string;
  brand: string;
  db_server: string;
  db_name: string;
  db_auth: DbAuth;
  db_user: string | null;
  password_saved: boolean;
  start_date: string | null;
  start_locked: boolean;
  time_zone: string;
  window_days: number;
  final_weight_tolerance_kg: string;
  today: string;
  bulk_warning_before: string;
}

export interface SetupForm {
  api_url: string;
  api_key: string | null;
  scale_id: string;
  brand: string;
  db_server: string;
  db_name: string;
  db_auth: DbAuth;
  db_user: string | null;
  db_password: string | null;
  start_date: string;
  time_zone: string | null;
  window_days: string | null;
  final_weight_tolerance_kg: string | null;
  confirmed_source_change: boolean;
  confirmed_start: boolean;
  confirmed_overwrite: boolean;
}

export interface FieldError {
  field: string;
  message: string;
}

export interface CheckResult {
  ok: boolean;
  message: string;
  todo: string | null;
  scale_name: string | null;
}

export type SaveResult =
  | { kind: "saved"; first_run: boolean; source_changed: boolean }
  | {
      kind: "needs_confirmation";
      confirm: "source_change" | "start" | "overwrite";
      title: string;
      message: string;
    }
  | { kind: "refused"; message: string }
  | { kind: "invalid"; errors: FieldError[] };

export type TestResult =
  | { kind: "checked"; database: CheckResult; system: CheckResult }
  | { kind: "invalid"; errors: FieldError[] };

export const api = {
  status: () => invoke<AppStatus>("get_status"),
  list: (list: ListName, offset: number) => invoke<ListView>("get_list", { list, offset }),
  setup: () => invoke<SetupView>("get_setup"),
  save: (form: SetupForm) => invoke<SaveResult>("save_setup", { form }),
  test: (form: SetupForm) => invoke<TestResult>("test_connections", { form }),
  resend: (externalId: string) => invoke<string>("resend", { externalId }),
  resendCode: (scaleCode: string) => invoke<string>("resend_code", { scaleCode }),
  setPaused: (paused: boolean) => invoke<string>("set_paused", { paused }),
  tryNow: () => invoke<void>("try_now"),
  diagnostics: () => invoke<string>("diagnostics"),
  checkUpdate: () => invoke<string>("check_update"),
  restartNow: () => invoke<void>("restart_now"),
  quit: () => invoke<void>("quit"),
  takePending: () => invoke<{ settings: boolean; quit: boolean }>("take_pending"),
};

export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return "Erro inesperado.";
}
