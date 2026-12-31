"use client";

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState, type ReactNode } from "react";

import { ClosedHarvestHint } from "@/components/shared/closed-harvest-hint";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import {
  NEGATIVE_BALANCE_UNCONFIRMED,
  isNegativeBalanceUnconfirmed,
} from "@/components/shared/negative-balance-confirm";
import {
  RefusedNoteLinks,
  RefusedTitleLink,
  SALE_INVOICED,
  TITLE_HAS_SETTLEMENTS,
} from "@/components/shared/settled-title-notice";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { harvestClosingKeys } from "@/lib/records/finance-keys";
import { invoiceKeys } from "@/lib/records/invoices";
import {
  movementKeys,
  reverseMovement,
  type Movement,
  type ReversibleRecord,
} from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";

export const REVERSE_LABEL = "Estornar";
export const REVERSE_NEGATIVE_LABEL = "Estornar assim";
export const REVERSE_NEGATIVE_QUESTION =
  "Estornar assim? Depois, registre a entrada ou a transferência que falta.";
export const REVERSE_PENDING_LABEL = "Estornando…";
export const REVERSE_STOCK_SENTENCE =
  "O estoque volta ao que era antes. O movimento original continua no histórico e um movimento de estorno é criado.";
export const INSUFFICIENT_STOCK_HINT =
  "O estoque já não tem a quantidade. Por exemplo, o grão comprado já foi vendido.";
export const INPUT_PURCHASE_INSUFFICIENT_STOCK_HINT =
  "O estoque já não tem tudo o que entrou nesta compra. Por exemplo, parte do insumo já foi usada.";

const INSUFFICIENT_STOCK_HINTS: Record<ReversibleRecord, string> = {
  purchase: INSUFFICIENT_STOCK_HINT,
  sale: INSUFFICIENT_STOCK_HINT,
  input_purchase: INPUT_PURCHASE_INSUFFICIENT_STOCK_HINT,
};

const FINANCE_SENTENCE: Record<ReversibleRecord, string> = {
  purchase:
    "O financeiro cancela a compra e estorna a conta a pagar dela. Se a conta já tem baixa, o estorno é recusado: estorne antes as baixas da conta.",
  sale:
    "O financeiro cancela a venda, e a conta a receber dela fica no histórico como “Estornada”. Se a venda foi precificada por fixações de um contrato, a quantidade volta a ficar livre nas fixações, e só a parte desta venda é estornada na conta a receber de cada uma. Se a conta já tem baixa, o estorno é recusado: estorne antes as baixas da conta.",
  input_purchase:
    "Todas as entradas desta compra de insumos são estornadas juntas. O financeiro cancela a compra e estorna a conta a pagar dela. Se a conta já tem baixa, o estorno é recusado: estorne antes as baixas da conta.",
};

const LINKED_NOTE_SENTENCE: Record<ReversibleRecord, string | null> = {
  purchase: "A nota ligada a esta compra, se houver, pode ser usada de novo: as opções ficam na página dela.",
  sale: null,
  input_purchase:
    "A nota ligada a esta compra, se houver, continua nela. Para usar a nota em outra compra, a ligação é trocada na própria nota, em “Editar”.",
};

const SUCCESS_MESSAGE: Record<ReversibleRecord, string> = {
  purchase: "Compra estornada.",
  sale: "Venda estornada.",
  input_purchase: "Compra de insumos estornada.",
};

const PURCHASE_REASON = { label: "Motivo do estorno", required: "Informe o motivo do estorno." };

const CLOSING_IN_FORCE = "harvest_closing_in_force";
const REREAD_CODES = ["movement_not_reversible", "conflict"];

export function reverseMovementTitle(record: ReversibleRecord, productName: string | null): string {
  if (record === "input_purchase") return "Estornar a compra de insumos?";
  const noun = record === "purchase" ? "a compra" : "a venda";
  return productName ? `Estornar ${noun} de ${productName}?` : `Estornar ${noun}?`;
}

export type ReverseMovementDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  movementId: string;
  record: ReversibleRecord;
  productName: string | null;
  notice?: ReactNode;
  extra?: ReactNode;
  onReversed?: (movement: Movement) => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function ReverseMovementDialog({
  open,
  onOpenChange,
  movementId,
  record,
  productName,
  notice,
  extra,
  onReversed,
  onCloseAutoFocus,
}: ReverseMovementDialogProps) {
  const queryClient = useQueryClient();
  const asksReason = record === "purchase";
  const [goesNegative, setGoesNegative] = useState(false);
  if (!open && goesNegative) setGoesNegative(false);
  const reverse = useMutation({
    mutationFn: (reason: string | null) => reverseMovement(movementId, goesNegative, reason),
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: movementKeys.all }),
        queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
        queryClient.invalidateQueries({ queryKey: harvestClosingKeys.all }),
        queryClient.invalidateQueries({ queryKey: invoiceKeys.all }),
      ]),
  });

  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={reverseMovementTitle(record, productName)}
      description={
        <>
          <span className="block">{REVERSE_STOCK_SENTENCE}</span>
          <span className="mt-2 block">{FINANCE_SENTENCE[record]}</span>
          {LINKED_NOTE_SENTENCE[record] ? <span className="mt-2 block">{LINKED_NOTE_SENTENCE[record]}</span> : null}
          {extra ? <span className="mt-2 block">{extra}</span> : null}
        </>
      }
      confirmLabel={goesNegative ? REVERSE_NEGATIVE_LABEL : REVERSE_LABEL}
      pendingLabel={REVERSE_PENDING_LABEL}
      reason={asksReason ? PURCHASE_REASON : undefined}
      onConfirm={async (reason) => {
        const movement = await reverse.mutateAsync(asksReason ? reason.replace(/\s+/g, " ") : null);
        notify.success(SUCCESS_MESSAGE[record]);
        onReversed?.(movement);
      }}
      codes={[
        "insufficient_stock",
        "movement_not_reversible",
        CLOSING_IN_FORCE,
        TITLE_HAS_SETTLEMENTS,
        SALE_INVOICED,
        NEGATIVE_BALANCE_UNCONFIRMED,
      ]}
      codeHints={{
        insufficient_stock: INSUFFICIENT_STOCK_HINTS[record],
        [NEGATIVE_BALANCE_UNCONFIRMED]: REVERSE_NEGATIVE_QUESTION,
        [TITLE_HAS_SETTLEMENTS]: (error) => RefusedTitleLink({ error }),
        [SALE_INVOICED]: (error) => RefusedNoteLinks({ error }),
        [CLOSING_IN_FORCE]: (error) => (
          <ClosedHarvestHint harvestId={isApiError(error) ? error.details.harvest_id : null} />
        ),
      }}
      notice={notice}
      onError={(error) => {
        if (isNegativeBalanceUnconfirmed(error)) setGoesNegative(true);
        if (isApiError(error) && REREAD_CODES.includes(error.code)) {
          void queryClient.invalidateQueries({ queryKey: movementKeys.all });
        }
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
