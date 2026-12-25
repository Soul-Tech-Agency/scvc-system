"use client";

import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { useCompanyWhileOpen } from "@/lib/active-company";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useCloseMonthAction } from "../api/period-close";
import { MONTH_ACCOUNTS_OPEN, openAccountsOf, type OpenAccount } from "../lib/errors";
import { DIALOG_TEXTS } from "../lib/texts";
import { withDialogMessage } from "./dialog-parts";
import { MissingAccounts } from "./missing-accounts";

const CODES = [
  MONTH_ACCOUNTS_OPEN,
  "period_not_ended",
  "period_already_closed",
  "invalid",
  "conflict",
  "forbidden",
  "network",
] as const;

export type CloseMonthDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  month: string;
  withFunrural: boolean;
  stockLocked: boolean;
  onClosed: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function CloseMonthDialog({
  open,
  onOpenChange,
  month,
  withFunrural,
  stockLocked,
  onClosed,
  onRefresh,
  onCloseAutoFocus,
}: CloseMonthDialogProps) {
  const close = useCloseMonthAction(useCompanyWhileOpen(open) ?? undefined);
  const [openAccounts, setOpenAccounts] = useState<OpenAccount[]>([]);
  const [wasOpen, setWasOpen] = useState(open);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setOpenAccounts([]);
  }

  const confirm = async () => {
    setOpenAccounts([]);
    try {
      await close.mutateAsync(month);
    } catch (error) {
      setOpenAccounts(openAccountsOf(error));
      if (isApiError(error) && (error.status === 422 || error.status === 409)) onRefresh();
      throw withDialogMessage(error);
    }
    notify.success(DIALOG_TEXTS.monthClosed);
    onClosed();
  };

  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      variant="default"
      title={DIALOG_TEXTS.closeMonthTitle(month)}
      description={
        <span className="flex flex-col gap-2">
          <span>{DIALOG_TEXTS.closeMonthBody(withFunrural, stockLocked)}</span>
          {stockLocked ? null : <span className="text-muted-foreground">{DIALOG_TEXTS.stockNotice}</span>}
        </span>
      }
      confirmLabel={DIALOG_TEXTS.closeMonth}
      pendingLabel={DIALOG_TEXTS.closing}
      onConfirm={confirm}
      codes={CODES}
      notice={openAccounts.length > 0 ? <MissingAccounts month={month} accounts={openAccounts} /> : null}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
