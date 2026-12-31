"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useRemoveRoutine, type Routine } from "../api/routines";

export const REMOVE_ROUTINE_TEXTS = {
  description:
    "Ela deixa de gerar execuções a partir de agora. As execuções que já existem continuam no histórico e no relatório. Esta ação não pode ser desfeita.",
  removed: "Rotina removida.",
};

export function RemoveRoutineDialog({
  routine,
  open,
  onOpenChange,
  onRemoved,
  onCloseAutoFocus,
}: {
  routine: Pick<Routine, "id" | "title"> | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveRoutine();
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={`Remover a rotina ${routine?.title ?? ""}?`}
      description={REMOVE_ROUTINE_TEXTS.description}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      onCloseAutoFocus={onCloseAutoFocus}
      onConfirm={async () => {
        if (!routine) return;
        try {
          await remove.mutateAsync(routine.id);
          notify.success(REMOVE_ROUTINE_TEXTS.removed);
        } catch (error) {
          if (!isApiError(error) || error.status !== 404) throw error;
        }
        onRemoved();
      }}
    />
  );
}
