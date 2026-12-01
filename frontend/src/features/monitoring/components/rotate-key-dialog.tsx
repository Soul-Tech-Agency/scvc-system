"use client";

import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useRotateCameraKey, type PublishUrls } from "../api/cameras";
import { PublishUrlDialog, type PublishedCamera, type PublishReveal } from "./publish-url-dialog";

export const ROTATE_TEXTS = {
  title: (name: string) => `Gerar nova chave para ${name}?`,
  description:
    "A URL que está na câmera para de funcionar na hora e a câmera desconecta. Para ela voltar a enviar imagens, você vai colar a nova URL no painel da câmera.",
  confirm: "Gerar nova chave",
  pending: "Gerando chave…",
  done: "Nova chave gerada.",
  removed: "Essa câmera foi removida.",
  refresh: "Atualizar",
};

export function RotateKeyFlow({
  camera,
  open,
  onOpenChange,
  onRemoved,
  onRefresh,
  returnFocus,
}: {
  camera: PublishedCamera | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onRefresh: () => void;
  returnFocus?: () => HTMLElement | null;
}) {
  const rotate = useRotateCameraKey();
  const [pending, setPending] = useState<PublishReveal | null>(null);
  const [shown, setShown] = useState<PublishReveal | null>(null);

  return (
    <>
      <ConfirmDialog
        open={open && camera !== null}
        onOpenChange={onOpenChange}
        title={ROTATE_TEXTS.title(camera?.name ?? "")}
        description={ROTATE_TEXTS.description}
        confirmLabel={ROTATE_TEXTS.confirm}
        pendingLabel={ROTATE_TEXTS.pending}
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
              {ROTATE_TEXTS.refresh}
            </Button>
          ),
        }}
        onCloseAutoFocus={(event) => {
          if (!pending) return;
          event.preventDefault();
          setShown(pending);
          setPending(null);
        }}
        onConfirm={async () => {
          if (!camera) return;
          const revealed: { publish: PublishUrls | null } = { publish: null };
          try {
            await rotate.mutateAsync({ id: camera.id, reveal: (urls) => { revealed.publish = urls; } });
          } catch (error) {
            if (!isApiError(error) || error.status !== 404) throw error;
            notify.info(ROTATE_TEXTS.removed);
            onRemoved();
            return;
          }
          const { publish } = revealed;
          revealed.publish = null;
          if (publish) setPending({ kind: "rotate", camera, publish });
        }}
      />
      <PublishUrlDialog
        reveal={shown}
        onDone={() => {
          setShown(null);
          notify.success(ROTATE_TEXTS.done);
        }}
        onCloseAutoFocus={(event) => {
          const target = returnFocus?.();
          if (!target) return;
          event.preventDefault();
          target.focus();
        }}
      />
    </>
  );
}
