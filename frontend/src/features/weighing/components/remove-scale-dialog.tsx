"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import { errorMessage } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useRemoveScale } from "../api/scales";
import { REFRESH_LABEL } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";

export type RemoveScaleDialogProps = {
  target: { id: string; name: string } | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onGone: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function RemoveScaleDialog({
  target,
  open,
  onOpenChange,
  onRemoved,
  onGone,
  onRefresh,
  onCloseAutoFocus,
}: RemoveScaleDialogProps) {
  const remove = useRemoveScale();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={`Remover a balança ${target?.name ?? ""}?`}
      description="Ela deixa de aceitar tickets: a automação desta balança passa a ser recusada. Os tickets e os códigos dela continuam no sistema. Esta ação não pode ser desfeita."
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["conflict"]}
      codeHints={{
        conflict: (
          <Button
            type="button"
            variant="outline"
            className="mt-2 text-foreground"
            onClick={() => {
              onOpenChange(false);
              onRefresh();
            }}
          >
            {REFRESH_LABEL}
          </Button>
        ),
      }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync(target.id);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          notify.error(errorMessage(error));
          onGone();
          return;
        }
        notify.success("Balança removida.");
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
