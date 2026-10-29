import {
  ArrowDownToLine,
  ArrowUpFromLine,
  CheckCircle2,
  CircleSlash,
  Hourglass,
  Link2Off,
  PencilLine,
  Trash2,
  Truck,
  Undo2,
  XCircle,
  type LucideIcon,
} from "lucide-react";

import { StatusBadge, type StatusBadgeVariant } from "@/components/shared/status-badge";

import type { Direction, StockStatus, Ticket } from "../api/tickets";
import { DIRECTION_LABELS, NOT_LINKED, REMOVED_AT_SCALE_LABEL, STOCK_STATUS_LABELS } from "../lib/labels";

export const STATUS_LOOK: Readonly<Record<StockStatus, { variant: StatusBadgeVariant; icon: LucideIcon }>> = {
  skipped: { variant: "outline", icon: CircleSlash },
  awaiting_links: { variant: "warning", icon: Link2Off },
  requested: { variant: "info", icon: Hourglass },
  posted: { variant: "success", icon: CheckCircle2 },
  rejected: { variant: "destructive", icon: XCircle },
  reversal_requested: { variant: "info", icon: Hourglass },
  reverted: { variant: "secondary", icon: Undo2 },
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

export function SituationBadge({ status }: { status: StockStatus }) {
  const look = STATUS_LOOK[status];
  return <StatusBadge variant={look.variant} icon={look.icon} label={STOCK_STATUS_LABELS[status]} />;
}

export function TicketMarks({
  ticket,
}: {
  ticket: Pick<Ticket, "corrected" | "third_party" | "scale_removal">;
}) {
  return (
    <>
      {ticket.scale_removal?.status === "open" ? (
        <StatusBadge variant="warning" icon={Trash2} label={REMOVED_AT_SCALE_LABEL} />
      ) : null}
      {ticket.corrected ? <StatusBadge variant="outline" icon={PencilLine} label="Corrigido" /> : null}
      {ticket.third_party ? <StatusBadge variant="outline" icon={Truck} label="Avulsa" /> : null}
    </>
  );
}

export function SituationWithMarks({
  ticket,
}: {
  ticket: Pick<Ticket, "stock_status" | "corrected" | "third_party" | "scale_removal">;
}) {
  return (
    <span className="flex flex-wrap items-center gap-1.5">
      <SituationBadge status={ticket.stock_status} />
      <TicketMarks ticket={ticket} />
    </span>
  );
}

export function NotLinkedBadge({ blocking }: { blocking: boolean }) {
  return <StatusBadge variant={blocking ? "warning" : "outline"} icon={Link2Off} label={NOT_LINKED} />;
}
