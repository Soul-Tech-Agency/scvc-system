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
import { Button } from "@/components/ui/button";
import { ApiError, isApiError } from "@/lib/api/api-error";
import { formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { harvestClosingKeys } from "@/lib/records/finance-keys";
import { invoiceKeys } from "@/lib/records/invoices";
import {
  INPUT_PURCHASE_UNDO_ASKS_REASON,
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

const APPLIED_HINT = "Se parte já foi aplicada, cancele a aplicação em Lavoura antes.";

export const INPUT_UNDO_TEXTS = {
  whole: "Tudo o que esta compra trouxe sai do estoque, e a conta a pagar fica “Estornada”.",
  nothingEntered: "Nada desta compra entrou no estoque. A conta a pagar fica “Estornada”.",
  receiptTitle: (day: string) => `Estornar o recebimento de ${formatDate(day)}?`,
  receipt:
    "Só o que chegou neste recebimento sai do estoque. A compra e a conta a pagar continuam, e a quantidade volta para “Falta receber”.",
  receiptDone: "Recebimento estornado.",
  wholeInsufficient: `${INPUT_PURCHASE_INSUFFICIENT_STOCK_HINT} ${APPLIED_HINT}`,
  receiptInsufficient: `O estoque já não tem tudo o que chegou neste recebimento. ${APPLIED_HINT}`,
  changed: "Esta compra mudou desde que você abriu. Atualize e tente de novo.",
  refresh: "Atualizar",
};

const INPUT_UNDO_CODES = ["conflict", "period_closed", "input_purchase_awaiting_stock", "input_purchase_not_waiting"];

const PURCHASE_REASON = { label: "Motivo do estorno", required: "Informe o motivo do estorno." };

const CLOSING_IN_FORCE = "harvest_closing_in_force";
const REREAD_CODES = ["movement_not_reversible", "conflict", "input_purchase_awaiting_stock"];

export function reverseMovementTitle(record: ReversibleRecord, productName: string | null): string {
  if (record === "input_purchase") return "Estornar a compra de insumos?";
  const noun = record === "purchase" ? "a compra" : "a venda";
  return productName ? `Estornar ${noun} de ${productName}?` : `Estornar ${noun}?`;
}

function withChangedText(error: unknown): unknown {
  if (!isApiError(error) || error.code !== "conflict") return error;
  return new ApiError({ status: error.status, code: error.code, message: INPUT_UNDO_TEXTS.changed });
}

export type ReverseMovementDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  movementId: string;
  record: ReversibleRecord;
  productName: string | null;
  receiptOn?: string | null;
  undoWithoutEntry?: { send: (reason: string) => Promise<unknown>; refresh: () => void; onUndone: () => void };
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
  receiptOn = null,
  undoWithoutEntry,
  notice,
  extra,
  onReversed,
  onCloseAutoFocus,
}: ReverseMovementDialogProps) {
  const queryClient = useQueryClient();
  const undoesInput = record === "input_purchase" && INPUT_PURCHASE_UNDO_ASKS_REASON;
  const asksReason = record === "purchase" || undoesInput;
  const linkedNote = receiptOn === null ? LINKED_NOTE_SENTENCE[record] : null;
  const wholeOrReceipt = receiptOn === null ? "purchase" : "receipt";
  const inputInsufficient =
    receiptOn === null ? INPUT_UNDO_TEXTS.wholeInsufficient : INPUT_UNDO_TEXTS.receiptInsufficient;
  const inputText = receiptOn === null ? INPUT_UNDO_TEXTS.whole : INPUT_UNDO_TEXTS.receipt;
  const [goesNegative, setGoesNegative] = useState(false);
  if (!open && goesNegative) setGoesNegative(false);
  const reverse = useMutation({
    mutationFn: (reason: string | null) =>
      reverseMovement(movementId, goesNegative, reason, undoesInput ? wholeOrReceipt : undefined),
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
      title={
        receiptOn === null ? reverseMovementTitle(record, productName) : INPUT_UNDO_TEXTS.receiptTitle(receiptOn)
      }
      description={
        <>
          {undoesInput ? (
            <span className="block">{undoWithoutEntry ? INPUT_UNDO_TEXTS.nothingEntered : inputText}</span>
          ) : (
            <>
              <span className="block">{REVERSE_STOCK_SENTENCE}</span>
              <span className="mt-2 block">{FINANCE_SENTENCE[record]}</span>
            </>
          )}
          {linkedNote ? <span className="mt-2 block">{linkedNote}</span> : null}
          {extra ? <span className="mt-2 block">{extra}</span> : null}
        </>
      }
      confirmLabel={goesNegative ? REVERSE_NEGATIVE_LABEL : REVERSE_LABEL}
      pendingLabel={REVERSE_PENDING_LABEL}
      reason={asksReason ? PURCHASE_REASON : undefined}
      onConfirm={async (reason) => {
        const sent = undoesInput || !asksReason ? reason : reason.replace(/\s+/g, " ");
        let movement: Movement | null = null;
        try {
          if (undoWithoutEntry) await undoWithoutEntry.send(reason);
          else movement = await reverse.mutateAsync(asksReason ? sent : null);
        } catch (error) {
          throw undoesInput ? withChangedText(error) : error;
        }
        notify.success(receiptOn === null ? SUCCESS_MESSAGE[record] : INPUT_UNDO_TEXTS.receiptDone);
        if (movement) onReversed?.(movement);
        else undoWithoutEntry?.onUndone();
      }}
      codes={[
        "insufficient_stock",
        "movement_not_reversible",
        CLOSING_IN_FORCE,
        TITLE_HAS_SETTLEMENTS,
        SALE_INVOICED,
        NEGATIVE_BALANCE_UNCONFIRMED,
        ...(undoesInput ? INPUT_UNDO_CODES : []),
      ]}
      codeHints={{
        insufficient_stock: undoesInput ? inputInsufficient : INSUFFICIENT_STOCK_HINTS[record],
        conflict: (
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="mt-1 text-foreground max-md:h-11"
            onClick={() => {
              undoWithoutEntry?.refresh();
              void queryClient.invalidateQueries({ queryKey: movementKeys.all });
            }}
          >
            {INPUT_UNDO_TEXTS.refresh}
          </Button>
        ),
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
