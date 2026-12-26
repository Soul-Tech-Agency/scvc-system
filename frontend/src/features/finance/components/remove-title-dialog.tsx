"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { notify } from "@/lib/notify";

import { useRemoveTitle, type Title } from "../api/titles";
import { isNotFound } from "../lib/page-errors";

export const REMOVE_TITLE_TEXTS = {
  description: "Ela sai da lista de contas. Só é possível enquanto não tem baixa. Esta ação não pode ser desfeita.",
  removed: "Conta removida.",
};

export function removeTitleTitle(title: Pick<Title, "description">): string {
  return `Remover a conta ${title.description}?`;
}

export function RemoveTitleDialog({
  target,
  open,
  onOpenChange,
  onRemoved,
  onGone,
  onCloseAutoFocus,
}: {
  target: Pick<Title, "id" | "description"> | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveTitle();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? removeTitleTitle(target) : ""}
      description={REMOVE_TITLE_TEXTS.description}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["title_generated", "title_has_settlements", "title_marked_for_reimbursement"]}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync(target.id);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        notify.success(REMOVE_TITLE_TEXTS.removed);
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
