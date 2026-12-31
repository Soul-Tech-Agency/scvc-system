"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";

import { useRemoveFreight, type Freight } from "../api/freights";
import { REMOVED_CARRIER_LABEL } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { titleHref } from "../lib/paths";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { TextLink } from "@/components/shared/text-link";

export const REMOVE_FREIGHT_TEXTS = {
  paid: "Ele sai da lista de fretes e a conta a pagar dele fica no histórico como Estornada. Só é possível enquanto a conta não tem baixa. Esta ação não pode ser desfeita.",
  notPaid: "Ele sai da lista de fretes. Esta ação não pode ser desfeita.",
  settledHint: "Estorne a baixa da conta a pagar do frete e tente de novo.",
  removed: "Frete removido.",
};

export function removeFreightTitle(freight: Pick<Freight, "carrier_name">): string {
  return `Remover o frete de ${freight.carrier_name ?? REMOVED_CARRIER_LABEL}?`;
}

function SettledHint({ titleId }: { titleId: string | null }) {
  const canSeeTitles = useCan("title:read");
  const advice = useSettlementAdvice();
  return (
    <>
      <span className="block">{advice(REMOVE_FREIGHT_TEXTS.settledHint)}</span>
      {canSeeTitles && titleId ? (
        <TextLink href={titleHref(titleId, "payable")} className="mt-1 inline-block">
          Ver a conta a pagar
        </TextLink>
      ) : null}
    </>
  );
}

export function RemoveFreightDialog({
  target,
  open,
  onOpenChange,
  onRemoved,
  onGone,
  onCloseAutoFocus,
}: {
  target: Pick<Freight, "id" | "carrier_name" | "company_pays" | "title_id"> | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveFreight();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? removeFreightTitle(target) : ""}
      description={target?.company_pays ? REMOVE_FREIGHT_TEXTS.paid : REMOVE_FREIGHT_TEXTS.notPaid}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["title_has_settlements"]}
      codeHints={{ title_has_settlements: <SettledHint titleId={target?.title_id ?? null} /> }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync(target.id);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        notify.success(REMOVE_FREIGHT_TEXTS.removed);
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
