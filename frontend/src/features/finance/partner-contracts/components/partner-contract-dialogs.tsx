"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import {
  useClosePartnerContract,
  useReopenPartnerContract,
  useRemovePartnerContract,
} from "../api/partner-contracts";
import type { PartnerContractListItem } from "../api/types";
import { isNotFound } from "../../lib/page-errors";
import { inSentence } from "../lib/names";

export const PARTNER_CONTRACT_DIALOG_TEXTS = {
  closeText: "Ele não recebe novas cargas. As cargas ligadas e as notas continuam. Você pode reabri-lo depois.",
  closeConfirm: "Encerrar contrato",
  closePending: "Encerrando…",
  closed: "Contrato encerrado.",
  reopenText: "Ele volta a receber cargas e pode ser alterado.",
  reopenConfirm: "Reabrir contrato",
  reopenPending: "Reabrindo…",
  reopened: "Contrato reaberto.",
  removeText: "Ele sai da lista de contratos de sócios, com as notas anexadas. Esta ação não pode ser desfeita.",
  removeConfirm: "Remover",
  removePending: "Removendo…",
  removed: "Contrato removido.",
};

export type PartnerContractTarget = Pick<
  PartnerContractListItem,
  "id" | "number" | "seller_name" | "buyer_name" | "version"
>;

export function closePartnerContractTitle(contract: PartnerContractTarget): string {
  return `Encerrar ${inSentence(contract)}?`;
}

export function reopenPartnerContractTitle(contract: PartnerContractTarget): string {
  return `Reabrir ${inSentence(contract)}?`;
}

export function removePartnerContractTitle(contract: PartnerContractTarget): string {
  return `Remover ${inSentence(contract)}?`;
}

type DialogBase = {
  target: PartnerContractTarget | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone: () => void;
  onGone: () => void;
  /** Re-reads the screen when the API refused because the contract changed (conflict, has loads). */
  onRefresh?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

const CONFLICT_CODES = ["conflict"] as const;
const REFUSAL_CODES: readonly string[] = ["conflict", "partner_contract_has_loads"];

function isRefusal(error: unknown): boolean {
  return isApiError(error) && REFUSAL_CODES.includes(error.code);
}

export function ClosePartnerContractDialog({ target, open, onOpenChange, onDone, onGone, onRefresh, onCloseAutoFocus }: DialogBase) {
  const close = useClosePartnerContract();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? closePartnerContractTitle(target) : ""}
      description={PARTNER_CONTRACT_DIALOG_TEXTS.closeText}
      confirmLabel={PARTNER_CONTRACT_DIALOG_TEXTS.closeConfirm}
      pendingLabel={PARTNER_CONTRACT_DIALOG_TEXTS.closePending}
      variant="default"
      codes={CONFLICT_CODES}
      onConfirm={async () => {
        if (!target) return;
        try {
          await close.mutateAsync({ id: target.id, version: target.version });
        } catch (error) {
          if (!isNotFound(error)) {
            if (isRefusal(error)) onRefresh?.();
            throw error;
          }
          onGone();
          return;
        }
        notify.success(PARTNER_CONTRACT_DIALOG_TEXTS.closed);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export function ReopenPartnerContractDialog({ target, open, onOpenChange, onDone, onGone, onRefresh, onCloseAutoFocus }: DialogBase) {
  const reopen = useReopenPartnerContract();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? reopenPartnerContractTitle(target) : ""}
      description={PARTNER_CONTRACT_DIALOG_TEXTS.reopenText}
      confirmLabel={PARTNER_CONTRACT_DIALOG_TEXTS.reopenConfirm}
      pendingLabel={PARTNER_CONTRACT_DIALOG_TEXTS.reopenPending}
      variant="default"
      codes={CONFLICT_CODES}
      onConfirm={async () => {
        if (!target) return;
        try {
          await reopen.mutateAsync({ id: target.id, version: target.version });
        } catch (error) {
          if (!isNotFound(error)) {
            if (isRefusal(error)) onRefresh?.();
            throw error;
          }
          onGone();
          return;
        }
        notify.success(PARTNER_CONTRACT_DIALOG_TEXTS.reopened);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export function RemovePartnerContractDialog({ target, open, onOpenChange, onDone, onGone, onRefresh, onCloseAutoFocus }: DialogBase) {
  const remove = useRemovePartnerContract();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? removePartnerContractTitle(target) : ""}
      description={PARTNER_CONTRACT_DIALOG_TEXTS.removeText}
      confirmLabel={PARTNER_CONTRACT_DIALOG_TEXTS.removeConfirm}
      pendingLabel={PARTNER_CONTRACT_DIALOG_TEXTS.removePending}
      codes={["partner_contract_has_loads", ...CONFLICT_CODES]}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync({ id: target.id, version: target.version });
        } catch (error) {
          if (!isNotFound(error)) {
            if (isRefusal(error)) onRefresh?.();
            throw error;
          }
          onGone();
          return;
        }
        notify.success(PARTNER_CONTRACT_DIALOG_TEXTS.removed);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
