import { FINANCE_SCOPE } from "@/features/finance/api/keys";

const all = [FINANCE_SCOPE, "period-close"] as const;

export const periodCloseKeys = {
  all,
  months: () => [...all, "months"] as const,
  monthsOfYear: (year: number) => [...all, "months", year] as const,
  month: (month: string) => [...all, "month", month] as const,
  reconciliations: () => [...all, "reconciliation"] as const,
  reconciliation: (accountId: string, month: string) => [...all, "reconciliation", accountId, month] as const,
  billToClose: (accountId: string, month: string) => [...all, "bill-to-close", accountId, month] as const,
  movements: (accountId: string, month: string) => [...all, "movements", accountId, month] as const,
  lastClosedAll: () => [...all, "last-closed"] as const,
  lastClosed: (fromYear: number) => [...all, "last-closed", fromYear] as const,
  writes: () => [...all, "write"] as const,
  uploadOutcome: (accountId: string, month: string) => [...all, "upload-outcome", accountId, month] as const,
};
