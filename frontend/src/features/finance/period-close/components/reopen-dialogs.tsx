"use client";

import { Info } from "lucide-react";
import { useId } from "react";

import { useCompanyWhileOpen } from "@/lib/active-company";
import { isApiError } from "@/lib/api/api-error";
import { formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useReopenAccount, useReopenMonth } from "../api/period-close";
import type { ReopenedMonths } from "../api/types";
import { alsoReopens } from "../lib/months";
import { DIALOG_TEXTS } from "../lib/texts";
import { isConflict } from "./dialog-parts";
import { ReasonDialog } from "./reason-dialog";

export function isAlreadyReopened(error: unknown): boolean {
  return isApiError(error) && error.status === 409 && error.code === "period_not_closed";
}

function OwnersLine({ ownerCount }: { ownerCount: number }) {
  return <p>{ownerCount === 1 ? DIALOG_TEXTS.onlyOwner : DIALOG_TEXTS.ownersTold}</p>;
}

export type ReopenAccountDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  accountId: string;
  accountName: string;
  month: string;
  closedAt: string | null;
  closedByName: string | null;
  preview: ReopenedMonths | null;
  ownerCount: number;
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
  preview,
  ownerCount,
  withFunrural,
  onReopened,
  onRefresh,
  onCloseAutoFocus,
}: ReopenAccountDialogProps) {
  const reopen = useReopenAccount(useCompanyWhileOpen(open) ?? undefined);
  const headingId = useId();
  const items = alsoReopens({ accountName, month, preview, withFunrural });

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
      <OwnersLine ownerCount={ownerCount} />
    </ReasonDialog>
  );
}

export type ReopenMonthDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  month: string;
  closedAt: string | null;
  ownerCount: number;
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
  ownerCount,
  withFunrural,
  stockLocked,
  onReopened,
  onRefresh,
  onCloseAutoFocus,
}: ReopenMonthDialogProps) {
  const reopen = useReopenMonth(useCompanyWhileOpen(open) ?? undefined);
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
        if (isAlreadyReopened(error)) {
          notify.info(DIALOG_TEXTS.monthAlreadyReopened);
          onRefresh();
          return true;
        }
        if (isConflict(error)) onRefresh();
        return false;
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      <p>{DIALOG_TEXTS.reopenMonthBody(withFunrural, stockLocked)}</p>
      <OwnersLine ownerCount={ownerCount} />
    </ReasonDialog>
  );
}
