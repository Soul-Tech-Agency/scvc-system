"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { harvestText } from "@/lib/records/harvests";

import { useRemoveHarvest } from "../api/harvests";
import { useRemoveProduct } from "../api/products";
import { isNotFound } from "../lib/page-errors";
import { TextLink } from "@/components/shared/text-link";
import { ALL_HARVESTS_PARAM } from "@/lib/default-harvest";

type Target = { id: string; name: string };

export type RemoveDialogProps = {
  target: Target | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

function StockHint({ text, href, linkLabel }: { text: string; href: string; linkLabel: string }) {
  const canSeeBalances = useCan("stock_balance:read");
  return (
    <>
      <span className="block">{text}</span>
      {canSeeBalances ? (
        <TextLink href={href} className="mt-1 inline-block">
          {linkLabel}
        </TextLink>
      ) : null}
    </>
  );
}

export function RemoveProductDialog({
  target,
  open,
  onOpenChange,
  onRemoved,
  onGone,
  onCloseAutoFocus,
}: RemoveDialogProps) {
  const remove = useRemoveProduct();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={`Remover o produto ${target?.name ?? ""}?`}
      description="Ele sai da lista de produtos. O estoque dele precisa estar zerado. Os movimentos já registrados continuam no histórico. Esta ação não pode ser desfeita."
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["product_has_stock", "product_is_residue_product"]}
      codeHints={{
        product_is_residue_product: (
          <TextLink href="/estoque/residuo-da-limpeza">Abrir Resíduo da limpeza</TextLink>
        ),
        product_has_stock: (
          <StockHint
            text="Zere o estoque do produto com uma saída, uma perda ou um ajuste, e tente de novo."
            href={`/estoque/saldos?produto=${target?.id ?? ""}&safra=${ALL_HARVESTS_PARAM}`}
            linkLabel="Ver saldos do produto"
          />
        ),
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
        notify.success("Produto removido.");
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export function RemoveHarvestDialog({
  target,
  open,
  onOpenChange,
  onRemoved,
  onGone,
  onCloseAutoFocus,
}: RemoveDialogProps) {
  const remove = useRemoveHarvest();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={`Remover a ${harvestText(target?.name ?? "")}?`}
      description="Ela sai da lista de safras. A safra precisa estar sem estoque. Os movimentos já registrados continuam no histórico. Esta ação não pode ser desfeita."
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["harvest_has_stock"]}
      codeHints={{
        harvest_has_stock: (
          <StockHint
            text="Zere o estoque desta safra e tente de novo."
            href={`/estoque/saldos?safra=${target?.id ?? ""}`}
            linkLabel="Ver saldos da safra"
          />
        ),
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
        notify.success("Safra removida.");
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
