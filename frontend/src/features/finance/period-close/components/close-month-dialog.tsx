"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useCloseMonthAction } from "../api/period-close";
import { DIALOG_TEXTS } from "../lib/texts";
import { withDialogMessage } from "./dialog-parts";

const CODES = ["month_accounts_open", "period_not_ended", "period_already_closed", "conflict", "forbidden", "network"] as const;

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
  const close = useCloseMonthAction();

  const confirm = async () => {
    try {
      await close.mutateAsync(month);
    } catch (error) {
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
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
