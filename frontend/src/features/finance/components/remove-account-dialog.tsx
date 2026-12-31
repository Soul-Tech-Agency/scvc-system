"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { formatYearMonth } from "@/lib/month";
import { notify } from "@/lib/notify";

import { useRemoveAccount } from "../api/accounts";
import { isNotFound } from "../lib/page-errors";
import { statementPath } from "../lib/paths";
import { TextLink } from "@/components/shared/text-link";

export const REMOVE_ACCOUNT_TEXTS = {
  description:
    "Ela sai da lista de contas. Só é possível com o saldo zerado. Os lançamentos que ela teve continuam no histórico. Se precisar dela de novo, restaure em “Contas removidas”.",
  balanceHint: "Zere o saldo com uma transferência ou um lançamento e tente de novo.",
  removed: "Conta removida.",
  ownerOnly: "Só um dono pode removê-la.",
};

export function closedMonthsDescription(month: string): string {
  return `Esta conta tem meses fechados até ${formatYearMonth(month)}. Removida, ela sai do fechamento. O histórico fica guardado.`;
}

export function removeAccountTitle(name: string): string {
  return `Remover a conta ${name}?`;
}

type Target = { id: string; name: string; last_closed_month?: string | null };

export type RemoveAccountDialogProps = {
  target: Target | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

function BalanceHint({ accountId }: { accountId: string }) {
  const canSeeTransactions = useCan("transaction:read");
  return (
    <>
      <span className="block">{REMOVE_ACCOUNT_TEXTS.balanceHint}</span>
      {canSeeTransactions ? (
        <TextLink href={statementPath(accountId)} className="mt-1 inline-block">
          Ver lançamentos
        </TextLink>
      ) : null}
    </>
  );
}

export function RemoveAccountDialog({
  target,
  open,
  onOpenChange,
  onRemoved,
  onGone,
  onCloseAutoFocus,
}: RemoveAccountDialogProps) {
  const remove = useRemoveAccount();
  const isOwner = useIsOwner();
  const closedThrough = target?.last_closed_month ?? null;
  const description = closedThrough
    ? `${closedMonthsDescription(closedThrough)}${isOwner ? "" : ` ${REMOVE_ACCOUNT_TEXTS.ownerOnly}`}`
    : REMOVE_ACCOUNT_TEXTS.description;
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={removeAccountTitle(target?.name ?? "")}
      description={description}
      confirmDisabled={closedThrough !== null && !isOwner}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["account_has_balance", "account_has_card", "account_has_closed_months"]}
      codeHints={{
        account_has_balance: target ? <BalanceHint accountId={target.id} /> : null,
      }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync({ id: target.id, confirmClosedMonths: closedThrough !== null });
        } catch (error) {
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        notify.success(REMOVE_ACCOUNT_TEXTS.removed);
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
