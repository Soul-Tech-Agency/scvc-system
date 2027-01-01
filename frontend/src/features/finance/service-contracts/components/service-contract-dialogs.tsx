"use client";

import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ApiError, isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { REOPEN_TEXTS } from "../../components/contract-dialogs";
import { isNotFound } from "../../lib/page-errors";
import {
  useCloseServiceContract,
  useRemoveServiceContract,
  useReopenServiceContract,
} from "../api/service-contracts";
import type { ServiceContract } from "../api/types";
import { inSentence } from "../lib/names";

export const SERVICE_DIALOG_TEXTS = {
  closeText:
    "Ele não recebe mais tickets nem medições. Os tickets vinculados que ainda não foram cobrados ficam sem cobrança. As medições já feitas continuam e podem ser estornadas. Para cobrar de novo, o dono precisa reabrir o contrato.",
  closeConfirm: "Encerrar contrato",
  closePending: "Encerrando…",
  closed: "Contrato encerrado.",
  reopenText:
    "Ele volta a receber tickets e medições, e os tickets vinculados que ainda não foram cobrados podem ser cobrados. Ficam registrados quem o reabriu e o motivo.",
  reopenConfirm: "Reabrir contrato",
  reopenPending: "Reabrindo…",
  reopened: "Contrato reaberto.",
  removeListText:
    "Ele sai da lista, com as vias assinadas. Só é possível sem tickets vinculados e sem medições. Esta ação não pode ser desfeita.",
  removePageText: "Ele sai da lista, com as vias assinadas. Esta ação não pode ser desfeita.",
  removeConfirm: "Remover",
  removePending: "Removendo…",
  removed: "Contrato removido.",
  conflict: "Este contrato de serviço foi alterado por outra pessoa. Atualize para ver o que mudou e tente de novo.",
  refresh: "Atualizar",
};

export type ServiceContractTarget = Pick<ServiceContract, "id" | "number" | "partner_name" | "version">;

type DialogBase = {
  target: ServiceContractTarget | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone: () => void;
  onGone: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

function asConflict(error: unknown): unknown {
  if (isApiError(error) && error.status === 409 && error.code === "conflict") {
    return new ApiError({ status: 409, code: "conflict", message: SERVICE_DIALOG_TEXTS.conflict });
  }
  return error;
}

function RefreshHint({ onRefresh }: { onRefresh: () => void }) {
  return (
    <Button type="button" variant="outline" size="sm" className="mt-2 text-foreground" onClick={onRefresh}>
      {SERVICE_DIALOG_TEXTS.refresh}
    </Button>
  );
}

export function CloseServiceContractDialog({ target, open, onOpenChange, onDone, onGone, onRefresh, onCloseAutoFocus }: DialogBase) {
  const close = useCloseServiceContract();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? `Encerrar ${inSentence(target)}?` : ""}
      description={SERVICE_DIALOG_TEXTS.closeText}
      confirmLabel={SERVICE_DIALOG_TEXTS.closeConfirm}
      pendingLabel={SERVICE_DIALOG_TEXTS.closePending}
      variant="default"
      codes={["conflict"]}
      codeHints={{ conflict: <RefreshHint onRefresh={() => { onOpenChange(false); onRefresh(); }} /> }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await close.mutateAsync(target.id);
        } catch (error) {
          if (isNotFound(error)) {
            onGone();
            return;
          }
          throw asConflict(error);
        }
        notify.success(SERVICE_DIALOG_TEXTS.closed);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export function ReopenServiceContractDialog({ target, open, onOpenChange, onDone, onGone, onRefresh, onCloseAutoFocus }: DialogBase) {
  const reopen = useReopenServiceContract();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? `Reabrir ${inSentence(target)}?` : ""}
      description={SERVICE_DIALOG_TEXTS.reopenText}
      confirmLabel={SERVICE_DIALOG_TEXTS.reopenConfirm}
      pendingLabel={SERVICE_DIALOG_TEXTS.reopenPending}
      variant="default"
      reason={{ label: REOPEN_TEXTS.reason, required: REOPEN_TEXTS.reasonRequired }}
      codes={["conflict"]}
      codeHints={{ conflict: <RefreshHint onRefresh={() => { onOpenChange(false); onRefresh(); }} /> }}
      onConfirm={async (reason) => {
        if (!target) return;
        try {
          await reopen.mutateAsync({ id: target.id, version: target.version, reason });
        } catch (error) {
          if (isNotFound(error)) {
            onGone();
            return;
          }
          if (isApiError(error) && error.code === "service_contract_open") {
            notify.info(error.message);
            onRefresh();
            return;
          }
          throw asConflict(error);
        }
        notify.success(SERVICE_DIALOG_TEXTS.reopened);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export function RemoveServiceContractDialog({
  target,
  open,
  onOpenChange,
  onDone,
  onGone,
  onRefresh,
  onCloseAutoFocus,
  text = SERVICE_DIALOG_TEXTS.removeListText,
}: DialogBase & { text?: string }) {
  const remove = useRemoveServiceContract();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? `Remover ${inSentence(target)}?` : ""}
      description={text}
      confirmLabel={SERVICE_DIALOG_TEXTS.removeConfirm}
      pendingLabel={SERVICE_DIALOG_TEXTS.removePending}
      codes={["service_contract_in_use", "conflict"]}
      blockingCodes={{ forbidden: null }}
      codeHints={{ conflict: <RefreshHint onRefresh={() => { onOpenChange(false); onRefresh(); }} /> }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync(target.id);
        } catch (error) {
          if (isNotFound(error)) {
            onGone();
            return;
          }
          if (isApiError(error) && error.code === "service_contract_in_use") onRefresh();
          throw asConflict(error);
        }
        notify.success(SERVICE_DIALOG_TEXTS.removed);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
