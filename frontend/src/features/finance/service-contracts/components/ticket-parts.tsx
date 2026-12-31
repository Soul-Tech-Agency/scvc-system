import { Quantity } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { formatCalendarDate } from "@/lib/formatters";

import { OverdueBadge, TitleStatusBadge } from "../../components/finance-badges";
import type { ServiceStatement, TicketSummary } from "../api/types";
import { MOISTURE_TEXTS, moistureOf, moistureText, receivablePath, ticketPath } from "../lib/names";
import { NoMoistureBadge, NotBillableBadge } from "./service-badges";

export function TicketCode({
  id,
  code,
  canOpen,
  newTab = false,
  className,
}: {
  id: string;
  code: string;
  canOpen: boolean;
  newTab?: boolean;
  className?: string;
}) {
  if (!canOpen) return <span className={`tabular-nums ${className ?? ""}`}>{code}</span>;
  return (
    <TextLink
      href={ticketPath(id)}
      className={className}
      {...(newTab ? { target: "_blank", rel: "noopener" } : {})}
    >
      <span className="tabular-nums">{code}</span>
      {newTab ? <span className="sr-only"> (abre em outra aba)</span> : null}
    </TextLink>
  );
}

export function KilosOverSacks({ grams }: { grams: number | null }) {
  if (grams === null) return <Quantity value={null} unit="kg" />;
  return <Quantity value={grams} unit="kg" also="sc" className="items-end" />;
}

export function MoistureCell({
  ticket,
  perPoint,
  billed,
}: {
  ticket: Pick<TicketSummary, "moisture_values">;
  perPoint: boolean;
  billed: boolean;
}) {
  const state = moistureOf(ticket);
  if (state.kind === "none") {
    return (
      <span className="flex flex-col items-start gap-1">
        <span aria-hidden="true">—</span>
        <span className="sr-only">{MOISTURE_TEXTS.noneHidden}</span>
        {perPoint && !billed ? <NoMoistureBadge /> : null}
      </span>
    );
  }
  const value = state.value;
  return (
    <span className="flex flex-col items-start gap-1">
      {value ? <span className="tabular-nums">{moistureText(value)}</span> : null}
      {state.kind === "many" && !billed ? (
        <span className="text-sm text-muted-foreground">{MOISTURE_TEXTS.many}</span>
      ) : null}
      {state.kind === "out-of-range" && !billed ? (
        <span className="text-sm text-muted-foreground">{MOISTURE_TEXTS.outOfRange}</span>
      ) : null}
    </span>
  );
}

export function NotBillableMark({ ticket, billed }: { ticket: Pick<TicketSummary, "moisture_values">; billed: boolean }) {
  const state = moistureOf(ticket);
  if (billed || (state.kind !== "many" && state.kind !== "out-of-range")) return null;
  return <NotBillableBadge />;
}

export function TitleSituation({ statement, canSeeTitles }: { statement: ServiceStatement; canSeeTitles: boolean }) {
  if (statement.status === "reversed") return <span className="text-sm">Desfeita com o estorno.</span>;
  if (statement.total === 0 || statement.title_id === null) {
    return <span className="text-sm">Sem conta: o total é R$ 0,00.</span>;
  }
  if (!canSeeTitles) return null;
  return (
    <span className="flex flex-col items-start gap-1">
      <span className="flex flex-wrap gap-1">
        {statement.title_status ? <TitleStatusBadge status={statement.title_status} kind="receivable" offsetOnly={statement.title_offset_only} offsetAmount={statement.title_encontro_amount} /> : null}
        {statement.title_overdue ? <OverdueBadge /> : null}
      </span>
      <TextLink href={receivablePath(statement.title_id)} className="text-sm">
        {statement.title_next_due_on ? `vence ${formatCalendarDate(statement.title_next_due_on)}` : "Ver a conta a receber"}
      </TextLink>
    </span>
  );
}
