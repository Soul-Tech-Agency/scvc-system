"use client";

import type { ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { TextLink } from "@/components/shared/text-link";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";

import { REFUND_PROOF_CODES } from "../../documents/components/refund-proof";
import { isNotFound } from "../../lib/page-errors";
import { REVERSAL_REASON } from "../../lib/reversal-reason";
import { PERIOD_CLOSED } from "../../period-close/lib/errors";
import { useRemoveIntercompanyPayment } from "../api/shared-accounts";
import { payableSettlementHref, receivableSettlementHref } from "../intercompany";
import { REVERSE_TEXTS, otherOwnerHint } from "../texts";

export type ReverseIntercompanyProps = {
  side: "expense" | "account";
  paymentId: string | null;
  companyId?: string;
  company: string;
  title: string;
  description: string;
  notice?: ReactNode;
  confirmDisabled?: boolean;
  beforeReverse?: () => Promise<void>;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onReversed: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function ReverseIntercompanyDialog({
  side,
  paymentId,
  companyId,
  company,
  title,
  description,
  notice,
  confirmDisabled,
  beforeReverse,
  open,
  onOpenChange,
  onReversed,
  onRefresh,
  onCloseAutoFocus,
}: ReverseIntercompanyProps) {
  const remove = useRemoveIntercompanyPayment(companyId);
  const canSeeTitles = useCan("title:read");
  const expense = side === "expense";
  const settlementLink =
    canSeeTitles && paymentId ? (
      <TextLink href={expense ? payableSettlementHref(paymentId) : receivableSettlementHref(paymentId)}>
        {expense ? REVERSE_TEXTS.seeSettlement : REVERSE_TEXTS.seeReceivable}
      </TextLink>
    ) : null;
  return (
    <ConfirmDialog
      open={open && paymentId !== null}
      onOpenChange={onOpenChange}
      title={title}
      description={description}
      notice={notice}
      confirmDisabled={confirmDisabled}
      confirmLabel={expense ? REVERSE_TEXTS.expenseConfirm : REVERSE_TEXTS.accountConfirm}
      pendingLabel={REVERSE_TEXTS.pending}
      codes={[
        "forbidden",
        "conflict",
        "intercompany_title_has_settlements",
        "installment_marked_for_reimbursement",
        PERIOD_CLOSED,
        ...REFUND_PROOF_CODES,
        ...(expense
          ? ["account_not_offered", "card_unavailable_in_other_company"]
          : ["card_bill_has_payment", "card_removed"]),
      ]}
      codeHints={{
        intercompany_title_has_settlements: settlementLink,
        account_not_offered: otherOwnerHint(company),
      }}
      blockingCodes={{ intercompany_payment_side_purged: null, card_purchase_has_refund: null }}
      reason={REVERSAL_REASON}
      onConfirm={async (reason) => {
        if (!paymentId) return;
        await beforeReverse?.();
        try {
          await remove.mutateAsync({ id: paymentId, reason });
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
  );
}
