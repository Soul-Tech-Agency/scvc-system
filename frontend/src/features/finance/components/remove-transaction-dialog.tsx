"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";

import { useRemoveTransaction, type Transaction } from "../api/transactions";
import { REMOVED_ACCOUNT_LABEL } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { titlePath } from "../lib/paths";
import { EXPLAINED_REVERSAL_REASON } from "../lib/reversal-reason";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { PERIOD_CLOSED } from "../period-close/lib/errors";
import { shortText } from "../lib/text-limits";
import { TextLink } from "@/components/shared/text-link";

export const REMOVE_TRANSACTION_TEXTS = {
  manualDescription:
    "O saldo da conta volta ao que era, e o lançamento continua no extrato, marcado como Estornado. Esta ação não pode ser desfeita.",
  transferTitle: "Estornar a transferência?",
  settlementHint: "Para desfazer este lançamento, estorne a baixa na página da conta.",
  removed: "Lançamento estornado.",
  transferRemoved: "Transferência estornada.",
};

export function removeTransactionTitle(transaction: Transaction): string {
  if (transaction.origin === "transfer") return REMOVE_TRANSACTION_TEXTS.transferTitle;
  return `Estornar o lançamento “${shortText(transaction.description)}”?`;
}

export function transferSides(transaction: Transaction): { from: string; to: string } {
  const own = transaction.account_name ?? REMOVED_ACCOUNT_LABEL;
  const other = transaction.counterpart_account_name ?? REMOVED_ACCOUNT_LABEL;
  return transaction.direction === "out" ? { from: own, to: other } : { from: other, to: own };
}

export function removeTransactionDescription(transaction: Transaction): string {
  if (transaction.origin !== "transfer") return REMOVE_TRANSACTION_TEXTS.manualDescription;
  const { from, to } = transferSides(transaction);
  return `Os dois lados são estornados: a saída de ${from} e a entrada em ${to}. Os dois saldos voltam ao que eram, e os dois lançamentos continuam no extrato, marcados como Estornado. Esta ação não pode ser desfeita.`;
}

function SettlementHint({ transaction }: { transaction: Transaction }) {
  const canSeeTitles = useCan("title:read");
  const advice = useSettlementAdvice();
  return (
    <>
      <span className="block">{advice(REMOVE_TRANSACTION_TEXTS.settlementHint)}</span>
      {canSeeTitles && transaction.title_id ? (
        <TextLink
          href={titlePath(transaction.title_id, transaction.direction === "in" ? "in" : "out")}
          className="mt-1 inline-block"
        >
          Ver a conta
        </TextLink>
      ) : null}
    </>
  );
}

export type RemoveTransactionDialogProps = {
  target: Transaction | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function RemoveTransactionDialog({
  target,
  open,
  onOpenChange,
  onRemoved,
  onGone,
  onCloseAutoFocus,
}: RemoveTransactionDialogProps) {
  const remove = useRemoveTransaction();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? removeTransactionTitle(target) : ""}
      description={target ? removeTransactionDescription(target) : ""}
      confirmLabel="Estornar"
      pendingLabel="Estornando…"
      codes={[
        "transaction_from_settlement",
        "transaction_on_card",
        "transaction_of_card_bill",
        "transaction_of_contract_advance",
        PERIOD_CLOSED,
      ]}
      codeHints={{
        transaction_from_settlement: target ? <SettlementHint transaction={target} /> : null,
      }}
      reason={EXPLAINED_REVERSAL_REASON}
      onConfirm={async (reason) => {
        if (!target) return;
        try {
          await remove.mutateAsync({ id: target.id, reason });
        } catch (error) {
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        notify.success(
          target.origin === "transfer"
            ? REMOVE_TRANSACTION_TEXTS.transferRemoved
            : REMOVE_TRANSACTION_TEXTS.removed,
        );
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
