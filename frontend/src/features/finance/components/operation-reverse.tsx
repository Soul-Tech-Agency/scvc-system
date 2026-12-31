"use client";

import { useState } from "react";

import { ReverseMovementDialog } from "@/components/shared/reverse-movement-dialog";
import { AdvanceReturnsNotice, SettledTitleNotice } from "@/components/shared/settled-title-notice";
import { useCan } from "@/lib/account/active-company-context";
import { returnedAdvance } from "@/lib/records/returned-advance";

import { useTitle } from "../api/titles";

export type ReverseTarget = {
  record: "purchase" | "sale";
  movementId: string;
  productName: string | null;
  titleId: string | null;
  titleHasSettlements: boolean;
  advance: number;
};

export function reverseTargetOf(
  record: "purchase" | "sale",
  operation: {
    product_name: string | null;
    title_id: string | null;
    title_has_settlements: boolean | null;
  } & Parameters<typeof returnedAdvance>[0],
  movementId: string | null,
): ReverseTarget | null {
  if (!movementId) return null;
  return {
    record,
    movementId,
    productName: operation.product_name,
    titleId: operation.title_id,
    titleHasSettlements: operation.title_has_settlements === true,
    advance: returnedAdvance(operation),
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
  const advance = shown?.advance ?? 0;
  const settledTitleId = shown?.titleHasSettlements && advance === 0 ? shown.titleId : null;
  const title = useTitle(settledTitleId ?? "", { enabled: canReadTitles && settledTitleId !== null });
  const notice = advance > 0 ? (
    <AdvanceReturnsNotice amount={advance} />
  ) : shown?.titleHasSettlements ? (
    canReadTitles && settledTitleId !== null ? (
      title.isPending ? undefined : (
        <SettledTitleNotice
          record={shown.record}
          amount={title.data ? title.data.settled_amount - (title.data.advance_amount ?? 0) : null}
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
