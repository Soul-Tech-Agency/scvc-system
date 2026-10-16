"use client";

import { useState } from "react";

import { ReverseMovementDialog } from "@/components/shared/reverse-movement-dialog";
import { SettledTitleNotice } from "@/components/shared/settled-title-notice";
import { useCan } from "@/lib/account/active-company-context";

import { useTitle } from "../api/titles";

export type ReverseTarget = {
  record: "purchase" | "sale";
  movementId: string;
  productName: string | null;
  titleId: string | null;
  titleHasSettlements: boolean;
};

export function reverseTargetOf(
  record: "purchase" | "sale",
  operation: {
    product_name: string | null;
    title_id: string | null;
    title_has_settlements: boolean | null;
  },
  movementId: string | null,
): ReverseTarget | null {
  if (!movementId) return null;
  return {
    record,
    movementId,
    productName: operation.product_name,
    titleId: operation.title_id,
    titleHasSettlements: operation.title_has_settlements === true,
  };
}

export function OperationReverse({
  target,
  onClose,
  onReversed,
  onCloseAutoFocus,
}: {
  target: ReverseTarget | null;
  onClose: () => void;
  onReversed?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const canReadTitles = useCan("title:read");
  const [last, setLast] = useState(target);
  if (target !== null && target !== last) setLast(target);
  const shown = target ?? last;
  const settledTitleId = shown?.titleHasSettlements ? shown.titleId : null;
  const title = useTitle(settledTitleId ?? "", { enabled: canReadTitles && settledTitleId !== null });
  const notice = shown?.titleHasSettlements ? (
    canReadTitles && settledTitleId !== null ? (
      title.isPending ? undefined : (
        <SettledTitleNotice
          record={shown.record}
          amount={title.data?.settled_amount ?? null}
          titleId={settledTitleId}
        />
      )
    ) : (
      <SettledTitleNotice record={shown.record} amount={null} titleId={null} />
    )
  ) : undefined;

  return (
    <ReverseMovementDialog
      open={target !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      movementId={shown?.movementId ?? ""}
      record={shown?.record ?? "purchase"}
      productName={shown?.productName ?? null}
      notice={notice}
      onReversed={() => onReversed?.()}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
