"use client";

import { useQuery } from "@tanstack/react-query";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { useCan } from "@/lib/account/active-company-context";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { GRAMS_PER_SACA } from "@/lib/units";

import { useRemoveContractLink } from "../api/contract-links";
import { contractQueryOptions, useCloseContract, useRemoveContract, type Contract } from "../api/contracts";
import { useRemoveFixation, type Fixation } from "../api/fixations";
import { contractInSentence } from "../lib/contracts";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { contractDeliveriesPath, titleHref } from "../lib/paths";
import { SackAbbr, sacks } from "./contract-parts";
import { TextLink } from "@/components/shared/text-link";

export const CONTRACT_DIALOG_TEXTS = {
  closeText:
    "Ele não recebe mais entregas, fixações nem ligações. O que já foi feito e as ligações continuam no histórico. Esta ação não pode ser desfeita.",
  closeConfirm: "Encerrar contrato",
  closePending: "Encerrando…",
  closed: "Contrato encerrado.",
  removeText:
    "Ele sai da lista de contratos, e as ligações dele também. Só é possível sem entregas nem fixações. Esta ação não pode ser desfeita.",
  removed: "Contrato removido.",
  removeBroker: "O corretor, as comissões e a conta a pagar dele também saem.",
  brokerPaid: "A conta a pagar do corretor já tem pagamento. Estorne a baixa dela antes de remover o contrato.",
  seePayable: "Ver a conta a pagar",
  fixationText:
    "Ela sai do contrato, e a conta a receber dela também. Só é possível enquanto nenhuma venda usa esta fixação. Esta ação não pode ser desfeita.",
  fixationInUse: "Uma venda já usa esta fixação. Para removê-la, desfaça antes essa venda.",
  fixationSales: "Ver as vendas deste contrato",
  fixationRemoved: "Fixação removida.",
  linkText:
    "Os dois contratos deixam de contar essa quantidade como coberta. Estoque, compras, vendas e contas não mudam. Esta ação não pode ser desfeita.",
  linkRemoved: "Ligação removida.",
};

export function missingValueText(cents: number): string {
  return `Faltam ${formatMoney(cents)}. O contrato fecha sem cobrar essa diferença.`;
}

type ContractTarget = Pick<Contract, "id" | "kind" | "number" | "partner_name"> &
  Partial<Pick<Contract, "brokerage" | "missing" | "missing_value" | "tolerated">>;

export function closeContractTitle(contract: ContractTarget): string {
  return `Encerrar ${contractInSentence(contract)}?`;
}

export function removeContractTitle(contract: ContractTarget): string {
  return `Remover ${contractInSentence(contract)}?`;
}

function RemoveBrokerageHint({ titleId }: { titleId: string | null }) {
  const canSeeTitles = useCan("title:read");
  return (
    <>
      <span className="block">{CONTRACT_DIALOG_TEXTS.brokerPaid}</span>
      {canSeeTitles && titleId ? (
        <TextLink href={titleHref(titleId, "payable")} className="mt-1 inline-block">
          {CONTRACT_DIALOG_TEXTS.seePayable}
        </TextLink>
      ) : null}
    </>
  );
}

export function removeFixationTitle(fixation: Pick<Fixation, "quantity" | "price_per_sack">): string {
  return `Remover a fixação de ${sacks(fixation.quantity)} a ${formatMoney(fixation.price_per_sack)} / sc?`;
}

export function removeLinkTitle(partnerName: string | null): string {
  return `Remover a ligação com ${partnerName ?? REMOVED_PARTNER_LABEL}?`;
}

type DialogBase = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone: () => void;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function CloseContractDialog({
  target,
  open,
  onOpenChange,
  onDone,
  onGone,
  onCloseAutoFocus,
}: DialogBase & { target: ContractTarget | null }) {
  const close = useCloseContract();
  const latest = useQuery({
    ...contractQueryOptions(target?.id ?? ""),
    enabled: open && target !== null,
    staleTime: 0,
    retry: false,
  });
  const tolerated = Boolean((latest.data ?? target)?.tolerated);
  const missing = sacks(tolerated ? 0 : ((latest.data ?? target)?.missing ?? 0));
  const missingValue = tolerated ? 0 : ((latest.data ?? target)?.missing_value ?? 0);
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? closeContractTitle(target) : ""}
      description={
        <>
          {missing !== sacks(0) ? (
            <span className="mb-2 block font-medium text-foreground tabular-nums">
              <SackAbbr text={`${missing === sacks(GRAMS_PER_SACA) ? "Faltou" : "Faltaram"} ${missing}.`} />
            </span>
          ) : null}
          {missingValue > 0 ? (
            <span className="mb-2 block font-medium text-foreground tabular-nums">{missingValueText(missingValue)}</span>
          ) : null}
          {CONTRACT_DIALOG_TEXTS.closeText}
        </>
      }
      confirmLabel={CONTRACT_DIALOG_TEXTS.closeConfirm}
      pendingLabel={CONTRACT_DIALOG_TEXTS.closePending}
      variant="default"
      onConfirm={async () => {
        if (!target) return;
        try {
          await close.mutateAsync(target.id);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        notify.success(CONTRACT_DIALOG_TEXTS.closed);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export function RemoveContractDialog({
  target,
  open,
  onOpenChange,
  onDone,
  onGone,
  onCloseAutoFocus,
}: DialogBase & { target: ContractTarget | null }) {
  const remove = useRemoveContract();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? removeContractTitle(target) : ""}
      description={
        target?.brokerage
          ? `${CONTRACT_DIALOG_TEXTS.removeText} ${CONTRACT_DIALOG_TEXTS.removeBroker}`
          : CONTRACT_DIALOG_TEXTS.removeText
      }
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["contract_in_use", "title_has_settlements"]}
      codeHints={{
        title_has_settlements: <RemoveBrokerageHint titleId={target?.brokerage?.title_id ?? null} />,
      }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync(target.id);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        notify.success(CONTRACT_DIALOG_TEXTS.removed);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

function FixationInUseHint({ contractId }: { contractId: string }) {
  const canSeeSales = useCan("sale:read");
  return (
    <>
      <span className="block">{CONTRACT_DIALOG_TEXTS.fixationInUse}</span>
      {canSeeSales ? (
        <TextLink href={contractDeliveriesPath("sale", contractId)} className="mt-1 inline-block">
          {CONTRACT_DIALOG_TEXTS.fixationSales}
        </TextLink>
      ) : null}
    </>
  );
}

export function RemoveFixationDialog({
  target,
  open,
  onOpenChange,
  onDone,
  onGone,
  onCloseAutoFocus,
}: DialogBase & { target: Fixation | null }) {
  const remove = useRemoveFixation();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? removeFixationTitle(target) : ""}
      description={CONTRACT_DIALOG_TEXTS.fixationText}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["fixation_in_use", "title_has_offset_history"]}
      codeHints={{ fixation_in_use: target ? <FixationInUseHint contractId={target.contract_id} /> : null }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync(target.id);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        notify.success(CONTRACT_DIALOG_TEXTS.fixationRemoved);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export function RemoveLinkDialog({
  target,
  partnerName,
  open,
  onOpenChange,
  onDone,
  onGone,
  onCloseAutoFocus,
}: DialogBase & { target: { id: string } | null; partnerName: string | null }) {
  const remove = useRemoveContractLink();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? removeLinkTitle(partnerName) : ""}
      description={CONTRACT_DIALOG_TEXTS.linkText}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync(target.id);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        notify.success(CONTRACT_DIALOG_TEXTS.linkRemoved);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
