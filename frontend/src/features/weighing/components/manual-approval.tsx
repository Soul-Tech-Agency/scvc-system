"use client";

import { useQuery } from "@tanstack/react-query";
import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { HARVEST_PAGE_SIZE, WITHOUT_HARVEST_LABEL } from "@/components/shared/harvest-select";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { formatDateTime, toCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { MANUAL_TICKET_APPROVE } from "@/lib/permissions";
import { harvestListQueryOptions } from "@/lib/records/harvests";
import { formatQuantity, kgDecimalToGrams } from "@/lib/units";

import { useDecideManualTicket } from "../api/manual-approval";
import { useOwnerBalances } from "../api/owner-balances";
import type { Ticket } from "../api/tickets";
import { EX_MEMBER, NOT_LINKED, OWN_STOCK_LABEL, situationOf } from "../lib/labels";
import { manualOf, type ManualInfo } from "../lib/manual-ticket";
import { NOTE_HAS_PURCHASE, discountsTotal, isGrainTicket, participantOf } from "../lib/ticket-view";
import { settledText } from "../lib/use-waited-ticket";
import { kilos, movementWord } from "./stock-dialogs";

export type ManualDecision = "approve" | "refuse";

export const APPROVE_LABEL = "Aprovar";
export const REFUSE_LABEL = "Recusar ticket";
export const WAITING_TEXT = "Este ticket foi digitado à mão. Ele só entra no estoque depois que um responsável aprovar.";
export const ASK_APPROVER = "Peça ao dono ou a quem tem a permissão “Aprovar ticket manual”.";
export const CORRECT_TO_ASK = "Quando alguém corrigir o ticket, ele volta a esperar aprovação.";
export const RELAUNCH_TO_APPROVE =
  "O ticket mudou e precisa de aprovação. Falta relançar: só depois disso um responsável pode aprovar.";
const LACKS_BALANCE = "Falta saldo: o estoque vai recusar até a entrada ser lançada.";
const BLOCKING = { conflict: null, manual_ticket_not_waiting: null, not_found: null };

type Approval = NonNullable<ManualInfo["approval"]>;

export function decidedText(approval: Approval): string {
  const name = approval.decided_by_name ?? EX_MEMBER;
  return approval.decided_at ? `${name}, ${formatDateTime(approval.decided_at)}` : name;
}

export function ManualApprovalContent({
  ticket,
  onDecide,
}: {
  ticket: Ticket;
  onDecide: (decision: ManualDecision) => void;
}) {
  const canDecide = useCan(MANUAL_TICKET_APPROVE);
  const approval = manualOf(ticket)?.approval;
  const refused = situationOf(ticket) === "aprovacao_recusada";
  return (
    <>
      <p>{refused ? "Um responsável recusou este ticket. Ele não entra no estoque." : WAITING_TEXT}</p>
      {refused && approval ? (
        <LabeledValueList className="text-foreground">
          <LabeledValue label="Recusado por" value={decidedText(approval)} />
          <LabeledValue label="Motivo" value={approval.reason} />
        </LabeledValueList>
      ) : null}
      {refused ? <p>{CORRECT_TO_ASK}</p> : null}
      {canDecide ? (
        <div className="mt-3 flex flex-col gap-2 sm:flex-row sm:flex-wrap">
          <Button type="button" className="max-sm:w-full" onClick={() => onDecide("approve")}>
            {APPROVE_LABEL}
          </Button>
          {refused ? null : (
            <Button
              type="button"
              variant="outline"
              className="text-foreground max-sm:w-full"
              onClick={() => onDecide("refuse")}
            >
              {REFUSE_LABEL}
            </Button>
          )}
        </div>
      ) : (
        <p>{ASK_APPROVER}</p>
      )}
    </>
  );
}

function partnerText(ticket: Ticket, role: "producer" | "customer"): string | null {
  const participant = participantOf(ticket, role);
  if (!participant) return null;
  return participant.own_stock ? OWN_STOCK_LABEL : (participant.partner_name ?? NOT_LINKED);
}

function harvestText(ticket: Ticket): string {
  if (ticket.without_harvest) return WITHOUT_HARVEST_LABEL;
  return ticket.harvest_name ?? "O estoque escolhe";
}

function ExitBalance({ ticket }: { ticket: Ticket }) {
  const canReadHarvests = useCan("harvest:read");
  const grain = isGrainTicket(ticket);
  const oneHarvest = ticket.without_harvest || ticket.harvest_id !== null;
  const stockChooses = grain && !oneHarvest;
  const crop = ticket.product?.product_subcategory ?? null;
  const balances = useOwnerBalances(ticket, true);
  const harvests = useQuery({
    ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE, ...(crop ? { crop } : {}) }),
    enabled: stockChooses && canReadHarvests,
  });
  const isError = balances.isError || harvests.isError;
  if (isError || balances.isLoading || harvests.isLoading) {
    return (
      <LabeledValue label="Saldo hoje" value={isError ? "Não foi possível ler o saldo agora." : "Carregando…"} />
    );
  }
  if (!balances.data) return null;
  const day = toCalendarDate(new Date(ticket.second_weighing_at));
  const later = harvests.data?.data.filter(({ starts_on }) => starts_on > day).map(({ id }) => id) ?? [];
  const today = balances.data.data
    .filter(({ harvest_id }) => (oneHarvest ? harvest_id === ticket.harvest_id : !harvest_id || !later.includes(harvest_id)))
    .reduce((sum, { quantity }) => sum + quantity, 0);
  const after = today - (kgDecimalToGrams(ticket.final_weight_kg) ?? 0);
  const refused = after < 0 && !grain && participantOf(ticket, "producer")?.own_stock;
  const everyHarvest = harvests.data ? "safras começadas até a pesagem" : "todas as safras";
  return (
    <>
      <LabeledValue label={stockChooses ? `Saldo hoje, ${everyHarvest}` : "Saldo hoje"} value={formatQuantity(today, "kg")} />
      <LabeledValue
        label="Depois desta saída"
        value={refused ? LACKS_BALANCE : `${formatQuantity(after, "kg")}${after < 0 ? " (negativo)" : ""}`}
      />
    </>
  );
}

function TicketFactsToApprove({ ticket }: { ticket: Ticket }) {
  const canReadBalances = useCan("stock_balance:read");
  const customer = partnerText(ticket, "customer");
  const discounts = discountsTotal(ticket);
  const plates = [ticket.tractor_plate, ...ticket.trailer_plates].filter(Boolean).join(", ");
  return (
    <LabeledValueList>
      <LabeledValue label="Produto" value={ticket.product?.product_name ?? NOT_LINKED} />
      <LabeledValue label="Produtor" value={partnerText(ticket, "producer")} />
      {customer ? <LabeledValue label="Cliente" value={customer} /> : null}
      <LabeledValue label="Data" value={formatDateTime(ticket.second_weighing_at)} />
      <LabeledValue label="Placas" value={plates || null} />
      <LabeledValue label="Peso bruto" value={kilos(ticket.gross_weight_kg)} />
      <LabeledValue label="Tara" value={kilos(ticket.tare_weight_kg)} />
      <LabeledValue label="Descontos" value={discounts > 0 ? kilos(discounts) : "Sem desconto"} />
      <LabeledValue label="Peso final" value={kilos(ticket.final_weight_kg)} />
      {isGrainTicket(ticket) ? <LabeledValue label="Safra" value={harvestText(ticket)} /> : null}
      {canReadBalances && ticket.direction === "outbound" ? <ExitBalance ticket={ticket} /> : null}
    </LabeledValueList>
  );
}

export function ManualApprovalDialog({
  ticket,
  version,
  decision,
  onClose,
  onDecided,
  onRefresh,
  onCloseAutoFocus,
}: {
  ticket: Ticket;
  version: number;
  decision: ManualDecision | null;
  onClose: () => void;
  onDecided: () => void;
  onRefresh: () => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const decide = useDecideManualTicket();
  const [shown, setShown] = useState<ManualDecision>("approve");
  if (decision !== null && decision !== shown) setShown(decision);
  const code = ticket.scale_code;
  const common = {
    open: decision !== null,
    onOpenChange: (next: boolean) => {
      if (!next) onClose();
    },
    pendingLabel: "Salvando…",
    blockingCodes: BLOCKING,
    onError: onRefresh,
    onCloseAutoFocus,
  };

  if (shown === "refuse") {
    return (
      <ConfirmDialog
        key="refuse"
        {...common}
        title={`Recusar o ticket manual ${code}?`}
        description="O ticket continua guardado e não entra no estoque. O motivo fica registrado com o seu nome e a data."
        confirmLabel={REFUSE_LABEL}
        reason={{ label: "Motivo da recusa", required: "Informe o motivo." }}
        onConfirm={async (reason) => {
          await decide.mutateAsync({ id: ticket.id, version, reason });
          notify.success(`Ticket ${code} recusado.`);
          onDecided();
        }}
      />
    );
  }
  return (
    <ConfirmDialog
      key="approve"
      {...common}
      variant="default"
      title={`Aprovar o ticket manual ${code}?`}
      description={`O estoque registra ${movementWord(ticket)} de ${kilos(ticket.final_weight_kg)}. Confira com o papel antes de aprovar.`}
      notice={<TicketFactsToApprove ticket={ticket} />}
      confirmLabel={APPROVE_LABEL}
      codes={["manual_ticket_harvest_closed", NOTE_HAS_PURCHASE]}
      onConfirm={async () => {
        const saved = await decide.mutateAsync({ id: ticket.id, version, reason: null });
        const situation = situationOf(saved);
        notify.success(
          situation === "requested"
            ? `Ticket ${code} aprovado e enviado ao estoque.`
            : `Ticket ${code} aprovado. ${settledText(situation)}`,
        );
        onDecided();
      }}
    />
  );
}
