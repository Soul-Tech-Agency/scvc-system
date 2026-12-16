"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { TextLink } from "@/components/shared/text-link";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useCloseAccount, useReconciliation } from "../api/period-close";
import type { AccountPeriodClose, StatementMode } from "../api/types";
import { reconciliationPath } from "../lib/paths";
import { DIALOG_TEXTS } from "../lib/texts";
import { isConflict, withDialogMessage } from "./dialog-parts";

const CODES = [
  "period_not_reconciled",
  "period_close_order",
  "period_closed",
  "counted_balance_differs",
  "first_close_month_missing",
  "period_not_ended",
  "period_already_closed",
  "invalid",
  "conflict",
  "forbidden",
  "network",
] as const;

const REFRESHING = new Set<string>(["period_not_reconciled", "period_close_order", "period_closed", "period_already_closed"]);

export type CloseAccountDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  accountId: string;
  accountName: string;
  month: string;
  mode: StatementMode;
  balanceCents?: number;
  countedCents?: number;
  isLastAccount: boolean;
  withFunrural: boolean;
  stockLocked: boolean;
  orderMonth: string;
  onClosed: (close: AccountPeriodClose) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function CloseAccountDialog({
  open,
  onOpenChange,
  accountId,
  accountName,
  month,
  mode,
  balanceCents,
  countedCents,
  isLastAccount,
  withFunrural,
  stockLocked,
  orderMonth,
  onClosed,
  onRefresh,
  onCloseAutoFocus,
}: CloseAccountDialogProps) {
  const close = useCloseAccount();
  const reconciliation = useReconciliation(accountId, month, { enabled: open && balanceCents === undefined });
  const balance = balanceCents ?? reconciliation.data?.balances.system_cents;

  const confirm = async () => {
    let result: AccountPeriodClose;
    try {
      result = await close.mutateAsync({
        accountId,
        month,
        ...(mode === "without_statement" && countedCents !== undefined ? { counted_balance_cents: countedCents } : {}),
      });
    } catch (error) {
      if (isConflict(error) || (isApiError(error) && REFRESHING.has(error.code))) onRefresh();
      throw withDialogMessage(error);
    }
    notify.success(result.month_closed ? DIALOG_TEXTS.accountAndMonthClosed(month) : DIALOG_TEXTS.accountClosed);
    onClosed(result);
  };

  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      variant="default"
      title={DIALOG_TEXTS.closeTitle(accountName, month)}
      description={
        <span className="flex flex-col gap-2">
          <span>{DIALOG_TEXTS.closeConsequence(month)}</span>
          {balance === undefined ? null : (
            <span>
              {mode === "without_statement"
                ? DIALOG_TEXTS.closeSummaryCounted(countedCents ?? balance)
                : DIALOG_TEXTS.closeSummaryStatement(balance)}
            </span>
          )}
          {isLastAccount ? <span>{DIALOG_TEXTS.lastAccount(month, withFunrural, stockLocked)}</span> : null}
          {isLastAccount && !stockLocked ? (
            <span className="text-muted-foreground">{DIALOG_TEXTS.stockNotice}</span>
          ) : null}
        </span>
      }
      confirmLabel={DIALOG_TEXTS.closeAccount}
      pendingLabel={DIALOG_TEXTS.closing}
      onConfirm={confirm}
      codes={CODES}
      codeHints={{
        period_close_order: (
          <TextLink href={reconciliationPath(orderMonth, accountId)}>{DIALOG_TEXTS.goToMonth(orderMonth)}</TextLink>
        ),
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
