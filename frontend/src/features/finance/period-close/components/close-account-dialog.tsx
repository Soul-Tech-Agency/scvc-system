"use client";

import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { TextLink } from "@/components/shared/text-link";
import { useCompanyWhileOpen } from "@/lib/active-company";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useCloseAccount } from "../api/period-close";
import type { AccountPeriodClose, StatementMode } from "../api/types";
import { reconciliationPath } from "../lib/paths";
import { errorMonth, notReconciledText, withMessage } from "../lib/errors";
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

const ORDER_CODE = "period_close_order";

const REFRESHING = new Set<string>(["period_not_reconciled", "period_close_order", "period_closed", "period_already_closed"]);

export type CloseAccountDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  accountId: string;
  accountName: string;
  month: string;
  mode: StatementMode;
  balanceCents: number;
  countedCents?: number;
  countedSummary?: (cents: number) => string;
  isLastAccount: boolean;
  withFunrural: boolean;
  stockLocked: boolean;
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
  countedSummary = DIALOG_TEXTS.closeSummaryCounted,
  isLastAccount,
  withFunrural,
  stockLocked,
  onClosed,
  onRefresh,
  onCloseAutoFocus,
}: CloseAccountDialogProps) {
  const close = useCloseAccount(useCompanyWhileOpen(open) ?? undefined);
  const [orderMonth, setOrderMonth] = useState<string | null>(null);
  const [wasOpen, setWasOpen] = useState(open);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setOrderMonth(null);
  }

  const confirm = async () => {
    let result: AccountPeriodClose;
    try {
      result = await close.mutateAsync({
        accountId,
        month,
        ...(mode === "without_statement" && countedCents !== undefined ? { counted_balance_cents: countedCents } : {}),
      });
    } catch (error) {
      setOrderMonth(errorMonth(error, ORDER_CODE));
      if (isConflict(error) || (isApiError(error) && REFRESHING.has(error.code))) onRefresh();
      const differences = notReconciledText(error);
      throw differences && isApiError(error) ? withMessage(error, differences) : withDialogMessage(error);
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
          <span>
            {mode === "without_statement"
              ? countedSummary(countedCents ?? balanceCents)
              : DIALOG_TEXTS.closeSummaryStatement(balanceCents)}
          </span>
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
      notice={
        orderMonth ? (
          <TextLink href={reconciliationPath(orderMonth, accountId)} className="self-start">
            {DIALOG_TEXTS.goToMonth(orderMonth)}
          </TextLink>
        ) : null
      }
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
