"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";

import { ReverseMovementDialog } from "@/components/shared/reverse-movement-dialog";
import { SettledTitleNotice } from "@/components/shared/settled-title-notice";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { INPUT_PURCHASE_UNDO_ASKS_REASON, reversibleRecord, type Movement } from "@/lib/records/movements";

import { inputPurchaseQueryOptions, useUndoInputPurchase, type InputPurchase } from "../api/input-purchases";
import { inputPurchaseKeys } from "../api/keys";
import { operationMovementParams, operationMovementsQueryOptions } from "../api/stock";
import { useTitle } from "../api/titles";
import { PURCHASE_REQUEST_TEXTS } from "./purchase-request-value";

export const AWAITING_ENTRIES_TEXT =
  "Aguardando o estoque: as entradas ainda não foram registradas. Costuma levar poucos segundos.";

const CARRIER_FREIGHT_UNDONE = "O frete é removido e a conta dele também fica “Estornada”.";

const noteFreed = (number: string) => `A nota ${number} fica livre para outra compra ou conta.`;

export function reversibleEntry(movements: readonly Movement[] | undefined): Movement | null {
  return movements?.find((movement) => reversibleRecord(movement) === "input_purchase") ?? null;
}

export function InputPurchaseReverse({
  purchase,
  onClose,
  onReversed,
  onCloseAutoFocus,
}: {
  purchase: Pick<
    InputPurchase,
    "id" | "title_id" | "title_has_settlements" | "purchase_request_number" | "freight_id" | "fiscal_note"
  > | null;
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
  const found = reversibleEntry(movements.data?.data);
  const [kept, setKept] = useState<Movement | null>(null);
  if (purchase === null ? kept !== null : found !== null && found.id !== kept?.id) setKept(found);
  const entry = found ?? (kept?.origin_id === purchase?.id ? kept : null);
  const queryClient = useQueryClient();
  const undo = useUndoInputPurchase();
  const withoutEntry =
    INPUT_PURCHASE_UNDO_ASKS_REASON && purchase !== null && movements.isSuccess && entry === null;
  const fresh = useQuery({ ...inputPurchaseQueryOptions(purchase?.id ?? ""), enabled: withoutEntry });
  const version = withoutEntry && fresh.data?.awaits_delivery ? fresh.data.version : undefined;
  const undoneToo =
    purchase === null || purchase.title_has_settlements
      ? []
      : [
          ...(INPUT_PURCHASE_UNDO_ASKS_REASON && purchase.freight_id !== null ? [CARRIER_FREIGHT_UNDONE] : []),
          ...(purchase.purchase_request_number ? [PURCHASE_REQUEST_TEXTS.undone(purchase.purchase_request_number)] : []),
          ...(purchase.fiscal_note ? [noteFreed(purchase.fiscal_note.number)] : []),
        ];
  const missing =
    purchase !== null &&
    movements.isSuccess &&
    entry === null &&
    (!withoutEntry || (fresh.isSuccess && version === undefined));
  const failed = purchase !== null && (movements.isError || (withoutEntry && fresh.isLoadingError));

  useEffect(() => {
    if (!missing && !failed) return;
    if (missing) notify.info(AWAITING_ENTRIES_TEXT);
    onClose();
  }, [missing, failed, onClose]);

  return (
    <ReverseMovementDialog
      open={purchase !== null && (entry !== null || version !== undefined)}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      movementId={entry?.id ?? ""}
      record="input_purchase"
      productName={null}
      undoWithoutEntry={
        purchase !== null && version !== undefined
          ? {
              send: (reason) => undo.mutateAsync({ id: purchase.id, version, reason }),
              refresh: () => void queryClient.invalidateQueries({ queryKey: inputPurchaseKeys.detail(purchase.id) }),
              onUndone: () => onReversed?.(),
            }
          : undefined
      }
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
      extra={undoneToo.join(" ") || undefined}
      onReversed={() => onReversed?.()}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
