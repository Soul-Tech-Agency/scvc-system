"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useRemoveShift, type ShiftSummary } from "../api/shifts";
import { REMOVED_DRYER, shiftTitle } from "../lib/labels";

export const SHIFT_REMOVED = "Turno removido.";

function removeText(count: number): string {
  if (count === 0) return "O turno sai da lista. Esta ação não pode ser desfeita.";
  if (count === 1) return "O turno e a leitura dele saem da lista. Esta ação não pode ser desfeita.";
  return `O turno e as ${count} leituras dele saem da lista. Esta ação não pode ser desfeita.`;
}

export function RemoveShiftDialog({
  shift,
  open,
  onOpenChange,
  onRemoved,
  onCloseAutoFocus,
}: {
  shift: ShiftSummary | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveShift();
  const title = shift ? `Remover o turno ${shiftTitle(shift)} no ${shift.dryer_name ?? REMOVED_DRYER}?` : "";
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={title}
      description={removeText(shift?.reading_count ?? 0)}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      onCloseAutoFocus={onCloseAutoFocus}
      onError={(error) => {
        if (isApiError(error) && error.status === 404) onRemoved();
      }}
      onConfirm={async () => {
        if (!shift) return;
        await remove.mutateAsync(shift.id);
        notify.success(SHIFT_REMOVED);
        onRemoved();
      }}
    />
  );
}
