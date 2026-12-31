"use client";

import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { isApiError } from "@/lib/api/api-error";
import { useCompanyWhileOpen } from "@/lib/active-company";
import { notify } from "@/lib/notify";

import { useRemoveCard } from "../api/cards";
import { CARD_TEXTS, removeCardTitle } from "../lib/card-texts";
import { isNotFound } from "../lib/page-errors";

export type RemoveCardDialogProps = {
  target: { id: string; name: string } | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function RemoveCardDialog({
  target,
  open,
  onOpenChange,
  onRemoved,
  onGone,
  onCloseAutoFocus,
}: RemoveCardDialogProps) {
  const remove = useRemoveCard(useCompanyWhileOpen(open) ?? undefined);
  const [confirmFor, setConfirmFor] = useState<string | null>(null);
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={removeCardTitle(target?.name ?? "")}
      description={CARD_TEXTS.removeDescription}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["card_has_balance", "account_has_closed_months"]}
      codeHints={{ account_has_closed_months: CARD_TEXTS.confirmClosedMonths }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync({ id: target.id, confirmClosedMonths: confirmFor === target.id });
        } catch (error) {
          if (isApiError(error) && error.code === "account_has_closed_months") setConfirmFor(target.id);
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        notify.success(CARD_TEXTS.removed);
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
