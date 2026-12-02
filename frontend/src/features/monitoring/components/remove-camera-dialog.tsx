"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useRemoveCamera } from "../api/cameras";

export const REMOVE_TEXTS = {
  title: (name: string) => `Remover a câmera ${name}?`,
  description:
    "Ela sai da lista e para de enviar imagens na hora. A URL colada nela deixa de funcionar. Esta ação não pode ser desfeita.",
  confirm: "Remover",
  pending: "Removendo…",
  removed: "Câmera removida.",
  alreadyRemoved: "Essa câmera já tinha sido removida.",
  refresh: "Atualizar",
};

export function RemoveCameraDialog({
  camera,
  open,
  onOpenChange,
  onRemoved,
  onRefresh,
  onCloseAutoFocus,
}: {
  camera: { id: string; name: string } | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: (alreadyRemoved: boolean) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveCamera();
  return (
    <ConfirmDialog
      open={open && camera !== null}
      onOpenChange={onOpenChange}
      title={REMOVE_TEXTS.title(camera?.name ?? "")}
      description={REMOVE_TEXTS.description}
      confirmLabel={REMOVE_TEXTS.confirm}
      pendingLabel={REMOVE_TEXTS.pending}
      codes={["conflict"]}
      codeHints={{
        conflict: (
          <Button
            type="button"
            variant="outline"
            className="mt-2 text-foreground"
            onClick={() => {
              onRefresh();
              onOpenChange(false);
            }}
          >
            {REMOVE_TEXTS.refresh}
          </Button>
        ),
      }}
      onCloseAutoFocus={onCloseAutoFocus}
      onConfirm={async () => {
        if (!camera) return;
        try {
          await remove.mutateAsync(camera.id);
        } catch (error) {
          if (!isApiError(error) || error.status !== 404) throw error;
          notify.info(REMOVE_TEXTS.alreadyRemoved);
          onRemoved(true);
          return;
        }
        notify.success(REMOVE_TEXTS.removed);
        onRemoved(false);
      }}
    />
  );
}
