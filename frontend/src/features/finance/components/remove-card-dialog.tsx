"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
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
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={removeCardTitle(target?.name ?? "")}
      description={CARD_TEXTS.removeDescription}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["card_has_balance"]}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync(target.id);
        } catch (error) {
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
