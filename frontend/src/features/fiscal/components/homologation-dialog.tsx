"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { notify } from "@/lib/notify";

import { useSetEnvironment } from "../api/fiscal-profile";

export const HOMOLOGATION_TEXTS = {
  title: "Voltar para homologação?",
  description:
    "As próximas notas vão para o ambiente de testes da SEFAZ e não têm valor fiscal. As notas já emitidas em produção não mudam.",
  confirm: "Voltar para homologação",
  pending: "Alterando…",
  success: "Ambiente alterado para homologação.",
} as const;

export function HomologationDialog({
  open,
  onOpenChange,
  onChanged,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onChanged: () => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const change = useSetEnvironment();
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={HOMOLOGATION_TEXTS.title}
      description={HOMOLOGATION_TEXTS.description}
      confirmLabel={HOMOLOGATION_TEXTS.confirm}
      pendingLabel={HOMOLOGATION_TEXTS.pending}
      variant="default"
      onConfirm={async () => {
        await change.mutateAsync("homologation");
        notify.success(HOMOLOGATION_TEXTS.success);
        onChanged();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
