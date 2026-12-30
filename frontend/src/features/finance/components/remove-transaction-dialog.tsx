"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";

import { useRemoveTransaction, type Transaction } from "../api/transactions";
import { REMOVED_ACCOUNT_LABEL } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { titlePath } from "../lib/paths";
import { TextLink } from "@/components/shared/text-link";

export const REMOVE_TRANSACTION_TEXTS = {
  manualDescription:
    "Ele sai do extrato e o saldo da conta volta ao que era. Esta ação não pode ser desfeita.",
  transferTitle: "Remover a transferência?",
  settlementHint: "Para desfazer este lançamento, estorne a baixa na página da conta.",
  removed: "Lançamento removido.",
  transferRemoved: "Transferência removida.",
};

export function removeTransactionTitle(transaction: Transaction): string {
  if (transaction.origin === "transfer") return REMOVE_TRANSACTION_TEXTS.transferTitle;
  return `Remover o lançamento «${transaction.description}»?`;
}

export function transferSides(transaction: Transaction): { from: string; to: string } {
  const own = transaction.account_name ?? REMOVED_ACCOUNT_LABEL;
  const other = transaction.counterpart_account_name ?? REMOVED_ACCOUNT_LABEL;
  return transaction.direction === "out" ? { from: own, to: other } : { from: other, to: own };
}

export function removeTransactionDescription(transaction: Transaction): string {
  if (transaction.origin !== "transfer") return REMOVE_TRANSACTION_TEXTS.manualDescription;
  const { from, to } = transferSides(transaction);
  return `Os dois lados saem: a saída de ${from} e a entrada em ${to}. Os dois saldos voltam ao que eram. Esta ação não pode ser desfeita.`;
}

function SettlementHint({ transaction }: { transaction: Transaction }) {
  const canSeeTitles = useCan("title:read");
  return (
    <>
      <span className="block">{REMOVE_TRANSACTION_TEXTS.settlementHint}</span>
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
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={[
        "transaction_from_settlement",
        "transaction_on_card",
        "transaction_of_card_bill",
        "transaction_of_contract_advance",
      ]}
      codeHints={{
        transaction_from_settlement: target ? <SettlementHint transaction={target} /> : null,
      }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync(target.id);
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
