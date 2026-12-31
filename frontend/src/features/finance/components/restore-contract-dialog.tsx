"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { TextLink } from "@/components/shared/text-link";
import { WarningNote } from "@/components/shared/warning-note";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useRestoreContract, type Contract } from "../api/contracts";
import { REMOVED_CONTRACT_TEXTS } from "../lib/contract-removal";
import { contractInSentence } from "../lib/contracts";
import { isNotFound } from "../lib/page-errors";
import { COMMERCIAL_PATHS } from "../lib/paths";

export const RESTORE_CONTRACT_TEXTS = {
  text: "Ele volta como estava, sem as ligações com outros contratos, sem a troca e sem o corretor. Cadastre de novo o que precisar. As vias assinadas voltam junto.",
  partnerRemoved:
    "O parceiro deste contrato foi removido. O contrato volta mostrando «Parceiro removido». Confira o cadastro em Parceiros.",
  pending: "Trazendo…",
  done: "Contrato de volta.",
  seeOther: "Ver o outro contrato",
};

export function RestoreContractDialog({
  target,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: {
  target: Contract | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const restore = useRestoreContract();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? `Trazer de volta ${contractInSentence(target)}?` : ""}
      description={
        <>
          {RESTORE_CONTRACT_TEXTS.text}{" "}
          {target?.partner_name === null ? (
            <span className="mt-3 block">
              <WarningNote>{RESTORE_CONTRACT_TEXTS.partnerRemoved}</WarningNote>
            </span>
          ) : null}
        </>
      }
      confirmLabel={REMOVED_CONTRACT_TEXTS.restore}
      pendingLabel={RESTORE_CONTRACT_TEXTS.pending}
      variant="default"
      codes={["contract_number_in_use"]}
      codeHints={{
        contract_number_in_use: target?.number ? (
          <TextLink
            href={`${COMMERCIAL_PATHS.contracts}?numero=${encodeURIComponent(target.number)}&situacao=todos`}
            className="mt-1 inline-block"
            onClick={() => onOpenChange(false)}
          >
            {RESTORE_CONTRACT_TEXTS.seeOther}
          </TextLink>
        ) : null,
      }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await restore.mutateAsync({ id: target.id, version: target.version ?? 0 });
        } catch (error) {
          if (!isNotFound(error) && !(isApiError(error) && error.code === "conflict")) throw error;
          notify.error(errorMessage(error));
          return;
        }
        notify.success(RESTORE_CONTRACT_TEXTS.done);
        onDone?.();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
