"use client";

import { useRouter } from "next/navigation";
import { createContext, useContext } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { formatWeightKg } from "@/lib/units";
import { notify } from "@/lib/notify";

import { revertWarning } from "../lib/closed-month";
import { isManualTicket } from "../lib/manual-ticket";
import { useEntryReversal } from "../api/entry-reversal";
import { isHeldAtScale } from "../api/scale-removals";
import { useTicketNote } from "../api/ticket-note";
import { useRemoveTicket, useRevertTicket, useTicketLinks, type Ticket } from "../api/tickets";
import { EXIT_COVERS_TICKET, coveredTicketOf, type CoveredTicket } from "../lib/do-not-post";
import { CALCULATING_UNDO, SEE_UNDO_LABEL, partUsedText, undoEntryHref } from "../lib/entry-reversal";
import { REFRESH_LABEL, ticketHref } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { discountsTotal, sentBeforeRule, stockWeightOf } from "../lib/ticket-view";
import { UNDO_REASON_REQUIRED } from "../schemas/reason-schema";
import { UndoLinks, isUndoRefused, undoLabel } from "./undo-links";

export const PAID_COMMISSION_STAYS =
  "Se a comissão do corretor já foi paga, o pagamento continua registrado e o sistema não desconta sozinho: se a carga voltar ao contrato, a comissão pode ser lançada inteira. Acerte a diferença com o corretor.";
export const OUTBOUND_FINANCE =
  `O financeiro cancela a venda ou a retirada que essa saída gerou. O valor da venda é estornado na conta a receber, que continua no histórico; a conta da retirada também continua, como Estornada. Se uma baixa da conta impedir, o sistema avisa e não desfaz o lançamento: estorne a baixa antes. Ao relançar o ticket, o financeiro cria a venda ou a retirada de novo. Uma venda nova começa sem o preço que você tinha digitado. ${PAID_COMMISSION_STAYS}`;
export const INBOUND_FINANCE = "A entrada não gera cobrança, então o financeiro não muda.";

const REMOVE_TEXT =
  "Ele sai da lista de tickets e nunca entra no estoque. A balança não consegue enviá-lo de novo. Esta ação não pode ser desfeita.";

const DUPLICATE_REMOVE_TEXT =
  "Remova só se for a mesma carga do ticket digitado: depois, as próximas viagens deste caminhão no mesmo dia entram no estoque sem esperar.";

export const MARKED_REMOVE_TEXT = "A saída digitada continua e fica livre para outro ticket.";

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

const CoveredTicketContext = createContext<CoveredTicket | null>(null);

function CoveredTicketLink() {
  const covered = useContext(CoveredTicketContext);
  return covered ? <TextLink href={ticketHref(covered.id)}>{`Ver o ticket ${covered.code}`}</TextLink> : null;
}

export function RevertTicketDialog({
  ticket,
  open,
  onOpenChange,
  onRefresh,
  onReverted,
  onCloseAutoFocus,
}: DialogProps & { onReverted?: (ticket: Ticket) => void }) {
  const router = useRouter();
  const revert = useRevertTicket();
  const links = useTicketLinks(ticket.id, open);
  const refused = isUndoRefused(links);
  const preview = useEntryReversal(ticket.direction === "inbound" ? ticket.stock_movement_id : null, open);
  const entry = preview.data?.pages[0];
  const used = !refused && (entry?.used ?? false);
  const calculating = !refused && preview.isFetching;
  const refresh = () => {
    onOpenChange(false);
    onRefresh();
  };
  return (
    <CoveredTicketContext.Provider value={coveredTicketOf(revert.error)}>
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
            {used ? null : (
              <span className="mt-3 block">Se o grão já saiu do estoque, o estoque pode recusar.</span>
            )}
            {ticket.closed_month ? <span className="mt-3 block">{revertWarning(ticket.closed_month)}</span> : null}
          </>
        }
        notice={
          <>
            {used ? null : <UndoLinks links={links} />}
            {used || calculating ? (
              <p role="status" className="text-sm font-medium">
                {entry && used ? partUsedText(entry) : CALCULATING_UNDO}
              </p>
            ) : null}
          </>
        }
        refused={refused}
        reason={used || preview.isFetching ? undefined : { label: "Motivo", required: UNDO_REASON_REQUIRED }}
        variant={used ? "default" : "destructive"}
        confirmLabel={used ? SEE_UNDO_LABEL : undoLabel(links)}
        pendingLabel="Desfazendo…"
        confirmDisabled={!used && (!links.isSuccess || preview.isFetching)}
        blockingCodes={{
          ticket_not_posted: <RefreshButton onClick={refresh} />,
          conflict: <RefreshButton onClick={refresh} />,
          [EXIT_COVERS_TICKET]: <CoveredTicketLink />,
        }}
        onConfirm={async (reason) => {
          if (used) {
            router.push(undoEntryHref(ticket.id));
            return;
          }
          const next = await revert.mutateAsync({ id: ticket.id, reason });
          notify.success("Desfazendo o lançamento no estoque.");
          onReverted?.(next);
        }}
        onError={(error) => {
          if (isForbidden(error)) void links.refetch();
        }}
        onCloseAutoFocus={onCloseAutoFocus}
      />
    </CoveredTicketContext.Provider>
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
  const note = useTicketNote(ticket.id, false).data;
  const tied = note?.meta.total === 1 ? note.data[0] : undefined;
  return (
    <CoveredTicketContext.Provider value={coveredTicketOf(remove.error)}>
      <ConfirmDialog
        open={open}
        onOpenChange={onOpenChange}
        title={`Remover o ticket ${ticket.scale_code}?`}
        description={
          <>
            {isManualTicket(ticket)
              ? manualRemoveText(ticket.scale_code)
              : isHeldAtScale(ticket)
              ? `${REMOVE_TEXT} O histórico e a auditoria ficam guardados.${ticket.do_not_post ? ` ${MARKED_REMOVE_TEXT}` : ""}`
              : ticket.do_not_post
              ? `${REMOVE_TEXT} ${MARKED_REMOVE_TEXT}`
              : (ticket.possible_duplicates ?? []).some((other) => !other.do_not_post)
              ? `${REMOVE_TEXT} ${DUPLICATE_REMOVE_TEXT}`
              : REMOVE_TEXT}
            {tied ? (
              <span className="mt-3 block">{`A nota ${tied.number} de ${tied.issuer_name} continua ligada a este ticket. Para ligá-la a outro, troque o ticket na página da nota.`}</span>
            ) : null}
          </>
        }
        reason={{ label: "Motivo", required: "Informe o motivo." }}
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        codes={["ticket_in_stock", "conflict"]}
        blockingCodes={{ [EXIT_COVERS_TICKET]: <CoveredTicketLink /> }}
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
        onConfirm={async (reason) => {
          await remove.mutateAsync({ id: ticket.id, reason });
          notify.success("Ticket removido.");
          onRemoved();
        }}
        onCloseAutoFocus={onCloseAutoFocus}
      />
    </CoveredTicketContext.Provider>
  );
}
