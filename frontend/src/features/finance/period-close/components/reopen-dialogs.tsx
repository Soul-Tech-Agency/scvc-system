"use client";

import { Info } from "lucide-react";
import { useId } from "react";

import { isApiError } from "@/lib/api/api-error";
import { formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import {
  useClosedCompanyMonths,
  useOwnerCount,
  useReopenAccount,
  useReopenMonth,
} from "../api/period-close";
import { alsoReopens } from "../lib/months";
import { DIALOG_TEXTS } from "../lib/texts";
import { isConflict } from "./dialog-parts";
import { ReasonDialog } from "./reason-dialog";

function isAlreadyReopened(error: unknown): boolean {
  return isApiError(error) && (error.status === 404 || error.code === "period_not_closed");
}

function OwnersLine({ open }: { open: boolean }) {
  const owners = useOwnerCount({ enabled: open });
  return <p>{owners.data === 1 ? DIALOG_TEXTS.onlyOwner : DIALOG_TEXTS.ownersTold}</p>;
}

export type ReopenAccountDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  accountId: string;
  accountName: string;
  month: string;
  closedAt: string | null;
  closedByName: string | null;
  lastClosedMonth: string | null;
  withFunrural: boolean;
  onReopened: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function ReopenAccountDialog({
  open,
  onOpenChange,
  accountId,
  accountName,
  month,
  closedAt,
  closedByName,
  lastClosedMonth,
  withFunrural,
  onReopened,
  onRefresh,
  onCloseAutoFocus,
}: ReopenAccountDialogProps) {
  const reopen = useReopenAccount();
  const headingId = useId();
  const last = lastClosedMonth && lastClosedMonth > month ? lastClosedMonth : month;
  const closedCompanyMonths = useClosedCompanyMonths(month, last, { enabled: open });
  const items = alsoReopens({ accountName, month, lastClosedMonth, closedCompanyMonths, withFunrural });

  return (
    <ReasonDialog
      open={open}
      onOpenChange={onOpenChange}
      title={DIALOG_TEXTS.reopenAccountTitle(accountName, month)}
      description={closedAt ? DIALOG_TEXTS.closedBy(formatDate(closedAt), closedByName) : null}
      confirmLabel={DIALOG_TEXTS.reopenAccount}
      pending={reopen.isPending}
      onReason={async (reason) => {
        await reopen.mutateAsync({ accountId, month, reason });
        notify.success(DIALOG_TEXTS.accountReopened);
        onReopened();
      }}
      onFailure={(error) => {
        if (isAlreadyReopened(error)) {
          notify.info(DIALOG_TEXTS.alreadyReopened);
          onRefresh();
          return true;
        }
        if (isConflict(error)) onRefresh();
        return false;
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      {items.length > 0 ? (
        <div className="flex gap-2 rounded-lg border border-info bg-info-soft px-4 py-3 text-info">
          <Info aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
          <div className="flex flex-col gap-1">
            <p id={headingId}>{DIALOG_TEXTS.alsoReopens}</p>
            <ul aria-labelledby={headingId} className="ml-4 list-disc">
              {items.map((item) => (
                <li key={item}>{item}</li>
              ))}
            </ul>
          </div>
        </div>
      ) : null}
      <OwnersLine open={open} />
    </ReasonDialog>
  );
}

export type ReopenMonthDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  month: string;
  closedAt: string | null;
  withFunrural: boolean;
  stockLocked: boolean;
  onReopened: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function ReopenMonthDialog({
  open,
  onOpenChange,
  month,
  closedAt,
  withFunrural,
  stockLocked,
  onReopened,
  onRefresh,
  onCloseAutoFocus,
}: ReopenMonthDialogProps) {
  const reopen = useReopenMonth();
  return (
    <ReasonDialog
      open={open}
      onOpenChange={onOpenChange}
      title={DIALOG_TEXTS.reopenMonthTitle(month)}
      description={closedAt ? DIALOG_TEXTS.monthClosedOn(formatDate(closedAt)) : null}
      confirmLabel={DIALOG_TEXTS.reopenMonth}
      pending={reopen.isPending}
      onReason={async (reason) => {
        await reopen.mutateAsync({ month, reason });
        notify.success(DIALOG_TEXTS.monthReopened);
        onReopened();
      }}
      onFailure={(error) => {
        if (isConflict(error) || (isApiError(error) && error.code === "period_not_closed")) onRefresh();
        return false;
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      <p>{DIALOG_TEXTS.reopenMonthBody(withFunrural, stockLocked)}</p>
      <p>{DIALOG_TEXTS.ownersTold}</p>
    </ReasonDialog>
  );
}
