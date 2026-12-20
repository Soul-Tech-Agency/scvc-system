"use client";

import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { TextLink } from "@/components/shared/text-link";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";

import { isNotFound } from "../../lib/page-errors";
import { ClosedMonthContext, ClosedMonthHint, PERIOD_CLOSED, periodClosedRefusal } from "../../period-close/components/period-closed";
import { useRemoveIntercompanyPayment } from "../api/shared-accounts";
import { payableSettlementHref, receivableSettlementHref } from "../intercompany";
import { REVERSE_TEXTS, otherOwnerHint } from "../texts";

export type ReverseIntercompanyProps = {
  side: "expense" | "account";
  paymentId: string | null;
  company: string;
  title: string;
  description: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onReversed: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function ReverseIntercompanyDialog({
  side,
  paymentId,
  company,
  title,
  description,
  open,
  onOpenChange,
  onReversed,
  onRefresh,
  onCloseAutoFocus,
}: ReverseIntercompanyProps) {
  const remove = useRemoveIntercompanyPayment();
  const [closedMonth, setClosedMonth] = useState<string | null>(null);
  const canSeeTitles = useCan("title:read");
  const expense = side === "expense";
  const settlementLink =
    canSeeTitles && paymentId ? (
      <TextLink href={expense ? payableSettlementHref(paymentId) : receivableSettlementHref(paymentId)}>
        {expense ? REVERSE_TEXTS.seeSettlement : REVERSE_TEXTS.seeReceivable}
      </TextLink>
    ) : null;
  return (
    <ClosedMonthContext value={closedMonth}>
      <ConfirmDialog
        open={open && paymentId !== null}
        onOpenChange={onOpenChange}
        title={title}
        description={description}
        confirmLabel={expense ? REVERSE_TEXTS.expenseConfirm : REVERSE_TEXTS.accountConfirm}
        pendingLabel={REVERSE_TEXTS.pending}
        codes={["forbidden", "intercompany_title_has_settlements", PERIOD_CLOSED, ...(expense ? ["account_not_offered"] : [])]}
        codeHints={{
          intercompany_title_has_settlements: settlementLink,
          account_not_offered: otherOwnerHint(company),
          [PERIOD_CLOSED]: <ClosedMonthHint />,
        }}
        onError={(error) => setClosedMonth(periodClosedRefusal(error)?.month ?? null)}
        blockingCodes={{ intercompany_payment_side_purged: null }}
        onConfirm={async () => {
          if (!paymentId) return;
          try {
            await remove.mutateAsync(paymentId);
          } catch (error) {
            if (!isNotFound(error)) throw error;
            notify.info(expense ? REVERSE_TEXTS.expenseGone : REVERSE_TEXTS.accountGone);
            onRefresh();
            return;
          }
          notify.success(expense ? REVERSE_TEXTS.expenseDone : REVERSE_TEXTS.accountDone);
          onReversed();
        }}
        onCloseAutoFocus={onCloseAutoFocus}
      />
    </ClosedMonthContext>
  );
}
