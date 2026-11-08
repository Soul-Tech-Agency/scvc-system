"use client";

import { useState } from "react";

import { TextLink } from "@/components/shared/text-link";
import { Badge } from "@/components/ui/badge";
import { useCan } from "@/lib/account/active-company-context";

import type { RowAction } from "../../components/row-actions";
import { PARTNER_CONTRACT_LABEL, partnerContractPath } from "../lib/names";
import { isLinkable, partnerContractOf } from "../lib/withdrawal-fields";
import { PartnerContractLinkDialog, UnlinkPartnerContractDialog } from "./partner-contract-link-dialog";
import { useCanLinkPartnerContract } from "./partner-contract-link-row";

export const LINK_MENU_TEXTS = {
  link: "Ligar a contrato de sócio",
  change: "Trocar o contrato de sócio",
  unlink: "Desligar do contrato de sócio",
} as const;

export type LinkTarget = { id: string; producer_name?: string | null; producer_id?: string | null; product_id?: string | null; product_name?: string | null };
export type LinkDialogState = { kind: "link" | "unlink"; withdrawal: LinkTarget } | null;

/** "[Contrato de sócio] 004/2026" under the date of a withdrawal (AC-25); nothing when it is not linked. */
export function PartnerContractLine({ withdrawal }: { withdrawal: object }) {
  const canRead = useCan("partner_contract:read");
  const contract = partnerContractOf(withdrawal);
  if (!contract) return null;
  return (
    <span className="flex flex-wrap items-center gap-1.5 text-sm text-muted-foreground">
      <Badge variant="outline">{contract.label || PARTNER_CONTRACT_LABEL}</Badge>
      {canRead ? <TextLink href={partnerContractPath(contract.id)}>{contract.number}</TextLink> : contract.number}
    </span>
  );
}

/** The menu items Ligar / Trocar / Desligar for a withdrawal, empty when the member or the withdrawal does not qualify. */
export function useLinkMenuItems() {
  const canLink = useCanLinkPartnerContract();
  return (withdrawal: LinkTarget & object, open: (state: NonNullable<LinkDialogState>) => void): RowAction[] => {
    if (!canLink) return [];
    if (partnerContractOf(withdrawal)) {
      return [
        { kind: "select", label: LINK_MENU_TEXTS.change, onSelect: () => open({ kind: "link", withdrawal }) },
        { kind: "select", label: LINK_MENU_TEXTS.unlink, onSelect: () => open({ kind: "unlink", withdrawal }) },
      ];
    }
    if (isLinkable(withdrawal)) {
      return [{ kind: "select", label: LINK_MENU_TEXTS.link, onSelect: () => open({ kind: "link", withdrawal }) }];
    }
    return [];
  };
}

export function useLinkDialogState() {
  const [state, setState] = useState<LinkDialogState>(null);
  return { state, open: (next: NonNullable<LinkDialogState>) => setState(next), close: () => setState(null) };
}

/** Both dialogs for the withdrawal chosen in a menu; `onDone` re-reads the screen. */
export function PartnerContractLinkDialogs({
  dialog,
  onClose,
  onDone,
}: {
  dialog: NonNullable<LinkDialogState> | null;
  onClose: () => void;
  onDone: () => void;
}) {
  const withdrawal = dialog?.withdrawal ?? null;
  const contract = withdrawal ? partnerContractOf(withdrawal) : null;
  const done = () => {
    onClose();
    onDone();
  };
  return (
    <>
      <PartnerContractLinkDialog
        open={dialog?.kind === "link"}
        onOpenChange={(open) => (open ? undefined : onClose())}
        withdrawalId={withdrawal?.id ?? ""}
        prefill={{ socio: withdrawal?.producer_id, produto: withdrawal?.product_id, sellerName: withdrawal?.producer_name, productName: withdrawal?.product_name }}
        onDone={done}
      />
      {contract && withdrawal ? (
        <UnlinkPartnerContractDialog
          open={dialog?.kind === "unlink"}
          onOpenChange={(open) => (open ? undefined : onClose())}
          withdrawalId={withdrawal.id}
          number={contract.number}
          sellerName={withdrawal.producer_name ?? null}
          partnerContractId={contract.id}
          onDone={done}
        />
      ) : null}
    </>
  );
}
