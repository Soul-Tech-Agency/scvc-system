"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { notify } from "@/lib/notify";

import { useRemoveTitle, type Title } from "../api/titles";
import { isNotFound } from "../lib/page-errors";
import { shortText } from "../lib/text-limits";
import { PURCHASE_REQUEST_TEXTS } from "./purchase-request-value";

export const REMOVE_TITLE_TEXTS = {
  description: (requestNumber: string | null) =>
    [
      "Ela sai da lista de contas. Só é possível enquanto não tem baixa.",
      ...(requestNumber ? [PURCHASE_REQUEST_TEXTS.undone(requestNumber)] : []),
      "Esta ação não pode ser desfeita.",
    ].join(" "),
  removed: "Conta removida.",
};

export function removeTitleTitle(title: Pick<Title, "description">): string {
  return `Remover a conta ${shortText(title.description)}?`;
}

export function RemoveTitleDialog({
  target,
  open,
  onOpenChange,
  onRemoved,
  onGone,
  onCloseAutoFocus,
}: {
  target: Pick<Title, "id" | "description" | "purchase_request_number"> | null;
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
      description={REMOVE_TITLE_TEXTS.description(target?.purchase_request_number ?? null)}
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
