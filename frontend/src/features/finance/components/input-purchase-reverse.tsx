"use client";

import { useQuery } from "@tanstack/react-query";
import { useEffect } from "react";

import { ReverseMovementDialog } from "@/components/shared/reverse-movement-dialog";
import { SettledTitleNotice } from "@/components/shared/settled-title-notice";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { reversibleRecord, type Movement } from "@/lib/records/movements";

import type { InputPurchase } from "../api/input-purchases";
import { operationMovementParams, operationMovementsQueryOptions } from "../api/stock";
import { useTitle } from "../api/titles";
import { PURCHASE_REQUEST_TEXTS } from "./purchase-request-value";

export const AWAITING_ENTRIES_TEXT =
  "Aguardando o estoque: as entradas ainda não foram registradas. Costuma levar poucos segundos.";

export function reversibleEntry(movements: readonly Movement[] | undefined): Movement | null {
  return movements?.find((movement) => reversibleRecord(movement) === "input_purchase") ?? null;
}

export function InputPurchaseReverse({
  purchase,
  onClose,
  onReversed,
  onCloseAutoFocus,
}: {
  purchase: Pick<InputPurchase, "id" | "title_id" | "title_has_settlements" | "purchase_request_number"> | null;
  onClose: () => void;
  onReversed?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const movements = useQuery({
    ...operationMovementsQueryOptions(operationMovementParams("input_purchase", purchase?.id ?? "")),
    enabled: purchase !== null,
  });
  const canReadTitles = useCan("title:read");
  const settledTitleId = purchase?.title_has_settlements ? purchase.title_id : null;
  const title = useTitle(settledTitleId ?? "", { enabled: canReadTitles && settledTitleId !== null });
  const entry = reversibleEntry(movements.data?.data);
  const missing = purchase !== null && movements.isSuccess && entry === null;
  const failed = purchase !== null && movements.isError;

  useEffect(() => {
    if (!missing && !failed) return;
    if (missing) notify.info(AWAITING_ENTRIES_TEXT);
    onClose();
  }, [missing, failed, onClose]);

  return (
    <ReverseMovementDialog
      open={purchase !== null && entry !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      movementId={entry?.id ?? ""}
      record="input_purchase"
      productName={null}
      notice={
        purchase?.title_has_settlements ? (
          canReadTitles && settledTitleId !== null ? (
            title.isPending ? undefined : (
              <SettledTitleNotice
                record="input_purchase"
                amount={title.data?.settled_amount ?? null}
                titleId={settledTitleId}
              />
            )
          ) : (
            <SettledTitleNotice record="input_purchase" amount={null} titleId={null} />
          )
        ) : undefined
      }
      extra={
        purchase?.purchase_request_number && !purchase.title_has_settlements
          ? PURCHASE_REQUEST_TEXTS.undone(purchase.purchase_request_number)
          : undefined
      }
      onReversed={() => onReversed?.()}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
