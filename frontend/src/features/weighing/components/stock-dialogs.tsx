"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import { formatWeightKg } from "@/lib/units";
import { notify } from "@/lib/notify";

import { isManualTicket } from "../api/manual-contract";
import { isHeldAtScale } from "../api/scale-removals";
import { useRemoveTicket, useRevertTicket, type Ticket } from "../api/tickets";
import { REFRESH_LABEL } from "../lib/labels";
import { discountsTotal, sentBeforeRule, stockWeightOf } from "../lib/ticket-view";

export const OUTBOUND_FINANCE =
  "O financeiro cancela a venda ou a retirada que essa saída gerou e remove a conta dela. Se a conta já tem baixa, ela é mantida e a venda ou a retirada fica como «Desfeita»: estorne a baixa antes. Ao relançar o ticket, o financeiro cria a venda ou a retirada de novo. Uma venda nova começa sem o preço que você tinha digitado.";
export const INBOUND_FINANCE = "A entrada não gera cobrança, então o financeiro não muda.";

const REMOVE_TEXT =
  "Ele sai da lista de tickets e nunca entra no estoque. A balança não consegue enviá-lo de novo. Esta ação não pode ser desfeita.";

export function manualRemoveText(code: string): string {
  return `Ele sai da lista de tickets e nunca entra no estoque. O número ${code} não será usado de novo. Esta ação não pode ser desfeita.`;
}

export function kilos(weight: number | string): string {
  return formatWeightKg(weight);
}

export function movementWord(ticket: Pick<Ticket, "direction">): string {
  return ticket.direction === "inbound" ? "a entrada" : "a saída";
}

type DialogProps = {
  ticket: Ticket;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

function RefreshButton({ onClick }: { onClick: () => void }) {
  return (
    <Button type="button" variant="outline" className="mt-2 text-foreground" onClick={onClick}>
      {REFRESH_LABEL}
    </Button>
  );
}

export function RevertTicketDialog({
  ticket,
  open,
  onOpenChange,
  onRefresh,
  onReverted,
  onCloseAutoFocus,
}: DialogProps & { onReverted?: (ticket: Ticket) => void }) {
  const revert = useRevertTicket();
  const refresh = () => {
    onOpenChange(false);
    onRefresh();
  };
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={`Desfazer o lançamento do ticket ${ticket.scale_code}?`}
      description={
        <>
          <span className="block">
            {`O estoque desfaz ${movementWord(ticket)} de ${kilos(stockWeightOf(ticket))} e o movimento continua no histórico. O ticket fica aqui, pronto para ser corrigido e relançado.`}
          </span>
          {sentBeforeRule(ticket) && discountsTotal(ticket) > 0 ? (
            <span className="mt-3 block">{`Ao relançar, o ticket entra pelo peso final (${kilos(ticket.final_weight_kg)}), não pelo líquido de antes.`}</span>
          ) : null}
          <span className="mt-3 block">
            {ticket.direction === "outbound" ? OUTBOUND_FINANCE : INBOUND_FINANCE}
          </span>
          <span className="mt-3 block">Se o grão já saiu do estoque, o estoque pode recusar.</span>
        </>
      }
      confirmLabel="Desfazer lançamento"
      pendingLabel="Desfazendo…"
      blockingCodes={{
        ticket_not_posted: <RefreshButton onClick={refresh} />,
        conflict: <RefreshButton onClick={refresh} />,
      }}
      onConfirm={async () => {
        const next = await revert.mutateAsync(ticket.id);
        notify.success("Desfazendo o lançamento no estoque.");
        onReverted?.(next);
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export function RemoveTicketDialog({
  ticket,
  open,
  onOpenChange,
  onRefresh,
  onRemoved,
  onCloseAutoFocus,
}: DialogProps & { onRemoved: () => void }) {
  const remove = useRemoveTicket();
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={`Remover o ticket ${ticket.scale_code}?`}
      description={
        isManualTicket(ticket)
          ? manualRemoveText(ticket.scale_code)
          : isHeldAtScale(ticket)
          ? `${REMOVE_TEXT} O histórico e a auditoria ficam guardados.`
          : REMOVE_TEXT
      }
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["ticket_in_stock", "conflict"]}
      codeHints={{
        conflict: (
          <RefreshButton
            onClick={() => {
              onOpenChange(false);
              onRefresh();
            }}
          />
        ),
      }}
      onConfirm={async () => {
        await remove.mutateAsync(ticket.id);
        notify.success("Ticket removido.");
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
