"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useRevokeIntegrationKey } from "../api/integration-keys";
import { ALREADY_REVOKED_TEXT, REVOKED_TEXT } from "./integration-key-labels";

export const REVOKE_DESCRIPTION =
  "Os programas que usam esta chave deixam de funcionar na hora. Esta ação não pode ser desfeita; para voltar a usar, crie uma chave nova.";

export function revokeTitle(name: string): string {
  return `Revogar a chave ${name}?`;
}

type Target = { id: string; name: string };

export type RevokeKeyDialogProps = {
  target: Target | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRevoked: () => void;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function RevokeKeyDialog({
  target,
  open,
  onOpenChange,
  onRevoked,
  onGone,
  onCloseAutoFocus,
}: RevokeKeyDialogProps) {
  const revoke = useRevokeIntegrationKey();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={revokeTitle(target?.name ?? "")}
      description={REVOKE_DESCRIPTION}
      confirmLabel="Revogar"
      pendingLabel="Revogando…"
      onConfirm={async () => {
        if (!target) return;
        try {
          await revoke.mutateAsync(target.id);
        } catch (error) {
          if (!isApiError(error) || error.status !== 404) throw error;
          notify.info(ALREADY_REVOKED_TEXT);
          onGone();
          return;
        }
        notify.success(REVOKED_TEXT);
        onRevoked();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
