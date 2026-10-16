"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { formatDateTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useRemoveBoardPrice, type BoardPrice } from "../api/board-prices";
import { REMOVED_PRODUCT_LABEL } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";

export const REMOVE_BOARD_PRICE_TEXTS = {
  description:
    "Ela sai do histórico, e a lousa anterior volta a valer a partir daquele momento. Só é possível se nenhuma compra ou venda usou este preço. Esta ação não pode ser desfeita.",
  inUse: "Uma compra ou venda já usou este preço. Para corrigir o preço de agora, lance uma lousa nova.",
  removed: "Lousa removida.",
};

export function boardPriceProduct(entry: Pick<BoardPrice, "product_name">): string {
  return entry.product_name ?? REMOVED_PRODUCT_LABEL;
}

export function removeBoardPriceTitle(entry: Pick<BoardPrice, "product_name" | "effective_at">): string {
  return `Remover a lousa de ${boardPriceProduct(entry)} de ${formatDateTime(entry.effective_at)}?`;
}

export function RemoveBoardPriceDialog({
  target,
  open,
  onOpenChange,
  onRemoved,
  onGone,
  onCloseAutoFocus,
}: {
  target: BoardPrice | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveBoardPrice();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? removeBoardPriceTitle(target) : ""}
      description={REMOVE_BOARD_PRICE_TEXTS.description}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["board_price_in_use"]}
      codeHints={{ board_price_in_use: REMOVE_BOARD_PRICE_TEXTS.inUse }}
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync(target.id);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        notify.success(REMOVE_BOARD_PRICE_TEXTS.removed);
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
