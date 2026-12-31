"use client";

import { useState, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { TextLink } from "@/components/shared/text-link";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import {
  MONEY_STATEMENTS,
  MoneyChoice,
  REFUND_CHOICE_TEXTS,
  REFUND_PROOF_CODES,
  REFUND_PROOF_REQUIRED,
  useRefundConfirmation,
  type MoneyOutcome,
  type RefundProof,
} from "../../documents/components/refund-proof";
import { isNotFound } from "../../lib/page-errors";
import { EXPLAINED_REVERSAL_REASON, REVERSAL_REASON } from "../../lib/reversal-reason";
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
  proof?: RefundProof;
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
  proof,
  open,
  onOpenChange: changeOpen,
  onReversed,
  onRefresh,
  onCloseAutoFocus,
}: ReverseIntercompanyProps) {
  const remove = useRemoveIntercompanyPayment(companyId);
  const confirmation = useRefundConfirmation(proof);
  const [money, setMoney] = useState<MoneyOutcome>("given_back");
  const statement = MONEY_STATEMENTS[money];
  const [proofRefused, setProofRefused] = useState(false);
  const proofField = proof?.field ?? null;
  const onOpenChange = (next: boolean) => {
    if (!next) {
      confirmation.reset();
      setMoney("given_back");
      setProofRefused(false);
    }
    changeOpen(next);
  };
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
      notice={
        notice ??
        (proofField || proofRefused ? (
          <MoneyChoice
            legend={REFUND_CHOICE_TEXTS.legend}
            options={[
              { value: "given_back", label: REFUND_CHOICE_TEXTS.givenBack },
              { value: "mistake", label: REFUND_CHOICE_TEXTS.mistake },
              { value: "wrong_data", label: REFUND_CHOICE_TEXTS.wrongData },
            ]}
            value={money}
            onChange={setMoney}
          >
            {statement ? null : proofField}
          </MoneyChoice>
        ) : null)
      }
      confirmDisabled={confirmDisabled || (!statement && proof?.preparing)}
      confirmLabel={expense ? REVERSE_TEXTS.expenseConfirm : REVERSE_TEXTS.accountConfirm}
      pendingLabel={REVERSE_TEXTS.pending}
      codes={[
        "forbidden",
        "conflict",
        "invalid",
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
      reason={statement ? EXPLAINED_REVERSAL_REASON : REVERSAL_REASON}
      onConfirm={async (reason) => {
        if (!paymentId) return;
        try {
          if (statement) await remove.mutateAsync({ id: paymentId, reason, ...statement });
          else await confirmation.reverse((flag) => remove.mutateAsync({ id: paymentId, reason, ...flag }));
        } catch (error) {
          if (isApiError(error) && error.code === REFUND_PROOF_REQUIRED) setProofRefused(true);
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
