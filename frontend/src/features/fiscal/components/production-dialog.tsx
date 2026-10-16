"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useSetEnvironment } from "../api/fiscal-profile";

export const PRODUCTION_TEXTS = {
  title: "Passar a emitir notas com valor fiscal?",
  description:
    "A partir de agora, cada nota emitida vale de verdade e vai para a SEFAZ de produção. Antes de continuar, confira as regras fiscais com o seu contador.",
  word: "PRODUÇÃO",
  cancel: "Cancelar",
  confirm: "Passar para produção",
  pending: "Alterando…",
  success: "Ambiente alterado para produção.",
} as const;

const INCOMPLETE = "fiscal_profile_incomplete";

export function ProductionDialog({
  open,
  onOpenChange,
  onChanged,
  onIncomplete,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onChanged: () => void;
  onIncomplete: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const change = useSetEnvironment();
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={PRODUCTION_TEXTS.title}
      description={PRODUCTION_TEXTS.description}
      confirmText={PRODUCTION_TEXTS.word}
      ignoreAccents
      confirmLabel={PRODUCTION_TEXTS.confirm}
      pendingLabel={PRODUCTION_TEXTS.pending}
      cancelLabel={PRODUCTION_TEXTS.cancel}
      variant="default"
      codes={[INCOMPLETE]}
      onConfirm={async () => {
        await change.mutateAsync("production");
        notify.success(PRODUCTION_TEXTS.success);
        onChanged();
      }}
      onError={(error) => {
        if (isApiError(error) && error.code === INCOMPLETE) onIncomplete();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
