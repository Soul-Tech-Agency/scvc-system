"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useRemoveReading, type Reading } from "../api/shifts";

export const READING_REMOVED = "Leitura removida.";

export function RemoveReadingDialog({
  shiftId,
  reading,
  open,
  onOpenChange,
  onRemoved,
  onConflict,
}: {
  shiftId: string;
  reading: Reading | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved?: () => void;
  onConflict: () => void;
}) {
  const remove = useRemoveReading(shiftId);
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={`Remover a leitura das ${reading ? formatTime(reading.read_at) : ""}?`}
      description="Ela sai da ficha e das médias do turno. Esta ação não pode ser desfeita."
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      onConfirm={async () => {
        if (!reading) return;
        try {
          await remove.mutateAsync(reading.id);
        } catch (error) {
          if (isApiError(error) && error.code === "conflict") {
            notify.error(errorMessage(error));
            onConflict();
            return;
          }
          throw error;
        }
        notify.success(READING_REMOVED);
        onRemoved?.();
      }}
    />
  );
}
