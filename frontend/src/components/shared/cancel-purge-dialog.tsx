"use client";

import { useMutation, useQueryClient } from "@tanstack/react-query";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { accountKeys, companyKeys } from "@/lib/account/keys";
import { companyQueryOptions } from "@/lib/account/queries";
import { NETWORK_ERROR_CODE, isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import {
  cancelPurge,
  companyPurgeKeys,
  type CompanyPurgeRequest,
  type PurgeTarget,
} from "@/lib/records/company-purge";

export const CANCEL_PURGE_LABEL = "Cancelar pedido";
export const CANCEL_PURGE_PENDING = "Cancelando…";
export const CANCEL_PURGE_BACK = "Voltar";
export const PURGE_CANCELED_TOAST = "Pedido cancelado.";
export const PURGE_ALREADY_CANCELED_TOAST = "Esse pedido já tinha sido cancelado.";
export const PURGE_NOT_CANCELABLE_CODE = "purge_not_cancelable";

const TEXTS = {
  active: {
    title: () => "Cancelar o pedido para apagar a companhia?",
    description:
      "Nada será apagado e a companhia continua como está. Os donos são avisados do cancelamento.",
  },
  removed: {
    title: (name: string) => `Cancelar o pedido para apagar ${name}?`,
    description:
      "Nada será apagado e a companhia continua removida, com os dados guardados. Os donos são avisados.",
  },
} as const;

function isNotFound(error: unknown): boolean {
  return isApiError(error) && error.status === 404;
}

export type CancelPurgeDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  target: PurgeTarget;
  companyName: string;
  onCanceled?: (request: CompanyPurgeRequest | null) => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function CancelPurgeDialog({
  open,
  onOpenChange,
  target,
  companyName,
  onCanceled,
  onCloseAutoFocus,
}: CancelPurgeDialogProps) {
  const queryClient = useQueryClient();
  const cancel = useMutation({
    mutationKey: companyPurgeKeys.cancel(target),
    mutationFn: () => cancelPurge(target),
  });
  const texts = TEXTS[target.kind];

  const reread = () =>
    target.kind === "active"
      ? queryClient.invalidateQueries({ queryKey: companyKeys.detail(target.companyId) })
      : queryClient.invalidateQueries({ queryKey: accountKeys.removedCompanies() });

  const companyStillThere = async (): Promise<boolean> => {
    if (target.kind === "removed") return true;
    try {
      await queryClient.fetchQuery({ ...companyQueryOptions(target.companyId), staleTime: 0 });
      return true;
    } catch {
      return false;
    }
  };

  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={texts.title(companyName)}
      description={texts.description}
      confirmLabel={CANCEL_PURGE_LABEL}
      pendingLabel={CANCEL_PURGE_PENDING}
      cancelLabel={CANCEL_PURGE_BACK}
      variant="default"
      onConfirm={async () => {
        let request: CompanyPurgeRequest | null = null;
        try {
          request = await cancel.mutateAsync();
        } catch (error) {
          if (!isNotFound(error)) throw error;
          if (await companyStillThere()) notify.info(PURGE_ALREADY_CANCELED_TOAST);
          await reread();
          onCanceled?.(null);
          return;
        }
        await Promise.all([
          reread(),
          queryClient.invalidateQueries({ queryKey: accountKeys.companyExports() }),
        ]);
        notify.success(PURGE_CANCELED_TOAST);
        onCanceled?.(request);
      }}
      codes={[PURGE_NOT_CANCELABLE_CODE, NETWORK_ERROR_CODE]}
      onError={(error) => {
        if (!isApiError(error) || error.code !== NETWORK_ERROR_CODE) void reread();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
