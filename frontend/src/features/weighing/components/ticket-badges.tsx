import {
  ArrowDownToLine,
  ArrowUpFromLine,
  Ban,
  CheckCircle2,
  CircleSlash,
  Copy,
  Hourglass,
  Link2Off,
  PenLine,
  PencilLine,
  TriangleAlert,
  Truck,
  Undo2,
  UserCheck,
  XCircle,
  type LucideIcon,
} from "lucide-react";

import { WITHOUT_HARVEST_LABEL } from "@/components/shared/harvest-select";
import { StatusBadge, type StatusBadgeVariant } from "@/components/shared/status-badge";

import { isManualTicket } from "../lib/manual-ticket";
import type { Direction, Ticket } from "../api/tickets";
import {
  DIRECTION_LABELS,
  MANUAL_MARK,
  MANUAL_MARK_TITLE,
  NOT_LINKED,
  SITUATION_LABELS,
  situationOf,
  type Situation,
  type SituationTicket,
} from "../lib/labels";
import { hasNoDiscount } from "../lib/ticket-view";
import { RedoMarks, ScaleChangeBadge } from "./scale-change-parts";
import { ScaleRemovalMarks } from "./scale-removal-parts";

export const WEIGHT_TO_CHECK = "Peso para conferir";

export const SITUATION_LOOK: Readonly<Record<Situation, { variant: StatusBadgeVariant; icon: LucideIcon }>> = {
  skipped: { variant: "outline", icon: CircleSlash },
  awaiting_links: { variant: "warning", icon: Link2Off },
  requested: { variant: "info", icon: Hourglass },
  posted: { variant: "success", icon: CheckCircle2 },
  rejected: { variant: "destructive", icon: XCircle },
  reversal_requested: { variant: "info", icon: Hourglass },
  reverted: { variant: "secondary", icon: Undo2 },
  conferir_duplicado: { variant: "warning", icon: Copy },
  nao_lancado: { variant: "outline", icon: Ban },
  esperando_aprovacao: { variant: "warning", icon: UserCheck },
  aprovacao_recusada: { variant: "destructive", icon: XCircle },
};

export function DirectionBadge({ direction }: { direction: Direction }) {
  return (
    <StatusBadge
      variant="outline"
      icon={direction === "inbound" ? ArrowDownToLine : ArrowUpFromLine}
      label={DIRECTION_LABELS[direction]}
    />
  );
}

export function SituationBadge({ ticket }: { ticket: SituationTicket }) {
  const situation = situationOf(ticket);
  const look = SITUATION_LOOK[situation];
  return <StatusBadge variant={look.variant} icon={look.icon} label={SITUATION_LABELS[situation]} />;
}

export function ManualBadge() {
  return <StatusBadge variant="outline" icon={PenLine} label={MANUAL_MARK} title={MANUAL_MARK_TITLE} />;
}

export function TicketMarks({
  ticket,
  manual = false,
}: {
  ticket: Pick<
    Ticket,
    "corrected" | "third_party" | "origin" | "manual" | "discounts" | "single_discount" | "without_harvest" | "weight_check"
  >;
  manual?: boolean;
}) {
  return (
    <>
      {manual ? <ManualBadge /> : null}
      {ticket.corrected ? <StatusBadge variant="outline" icon={PencilLine} label="Corrigido" /> : null}
      {ticket.third_party && !isManualTicket(ticket) ? <StatusBadge variant="outline" icon={Truck} label="Avulsa" /> : null}
      {ticket.without_harvest ? <StatusBadge variant="outline" icon={CircleSlash} label={WITHOUT_HARVEST_LABEL} /> : null}
      {ticket.weight_check && !ticket.weight_check.checked ? (
        <StatusBadge variant="warning" icon={TriangleAlert} label={WEIGHT_TO_CHECK} />
      ) : null}
      {ticket.single_discount && !ticket.single_discount.approval ? (
        <StatusBadge variant="warning" icon={TriangleAlert} label={hasNoDiscount(ticket) ? "Sem desconto" : "Um só desconto"} />
      ) : null}
    </>
  );
}

export function SituationWithMarks({
  ticket,
  manual = false,
}: {
  manual?: boolean;
  ticket: SituationTicket &
    Pick<
      Ticket,
      | "corrected"
      | "third_party"
      | "corrections"
      | "origin"
      | "manual"
      | "discounts"
      | "single_discount"
      | "without_harvest"
      | "weight_check"
    > &
    Partial<Pick<Ticket, "scale_removal" | "stock_negative_balance">>;
}) {
  return (
    <span className="flex flex-wrap items-center gap-1.5">
      <SituationBadge ticket={ticket} />
      <TicketMarks ticket={ticket} manual={manual} />
      {ticket.stock_negative_balance ? <StatusBadge variant="warning" icon={TriangleAlert} label="Saldo negativo" /> : null}
      <ScaleRemovalMarks removal={ticket.scale_removal ?? null} short />
      <ScaleChangeBadge ticket={ticket} />
      <RedoMarks ticket={ticket} />
    </span>
  );
}

export function NotLinkedBadge({ blocking }: { blocking: boolean }) {
  return <StatusBadge variant={blocking ? "warning" : "outline"} icon={Link2Off} label={NOT_LINKED} />;
}
