"use client";

import { useId, useState, type ReactNode } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { HomologationBadge, InvoiceStatusBadge } from "@/components/shared/invoice-badges";
import { LabeledValue } from "@/components/shared/labeled-value";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { formatMoney } from "@/lib/formatters";
import { isHomologation, issueStatusOf, type Invoice } from "@/lib/records/invoices";

import { useSaleNotes, useTicketNote } from "../api/ticket-note";
import type { Ticket } from "../api/tickets";
import { isForbidden } from "../lib/page-errors";
import { participantOf } from "../lib/ticket-view";

const TEXTS = {
  label: "Nota",
  none: "Nenhuma nota ligada a este ticket.",
  tie: "Ligar a uma nota",
  loading: "Carregando…",
  error: "Não foi possível carregar a nota deste ticket.",
  saleError: "Não foi possível carregar a nota da venda deste ticket.",
  undone: "venda desfeita",
};

export type TieNoteWindow = {
  ticket: { id: string; code: string; producerId: string | null };
  lineId: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
};

export type RenderTieNote = (tieNote: TieNoteWindow) => ReactNode;

function NoteLink({ note, name, undone = false }: { note: Invoice; name: string | null; undone?: boolean }) {
  return (
    <TextLink href={`/fiscal/notas/${note.id}`} className="tabular-nums">
      {[`Nota ${note.number}`, name, formatMoney(note.total), undone && TEXTS.undone].filter(Boolean).join(" · ")}
    </TextLink>
  );
}

function SaleNotes({ ticketId }: { ticketId: string }) {
  const canReadSales = useCan("sale:read");
  const canReadNotes = useCan("invoice:read");
  const applies = canReadSales && canReadNotes;
  const { data: notes, error, refetch } = useSaleNotes(ticketId, applies);
  if (!applies || isForbidden(error) || notes?.length === 0 || (!notes && !error)) return null;

  const value = notes ? (
    <ul className="flex flex-col gap-2">
      {notes.map((note) => {
        const status = issueStatusOf(note);
        return (
          <li key={note.id} className="flex flex-wrap items-center gap-2">
            <NoteLink note={note} name={note.recipient_name} undone={note.undone} />
            {status ? <InvoiceStatusBadge status={status} /> : null}
            {isHomologation(note) ? <HomologationBadge /> : null}
          </li>
        );
      })}
    </ul>
  ) : (
    <ErrorAlert message={TEXTS.saleError} onRetry={() => void refetch()} />
  );
  return <LabeledValue label={TEXTS.label} value={value} />;
}

function EntryNote({ ticket, renderTieNote }: { ticket: Ticket; renderTieNote?: RenderTieNote }) {
  const lineId = useId();
  const canRead = useCan("invoice:read");
  const canUpdate = useCan("invoice:update");
  const [tying, setTying] = useState(false);
  const { data, error, refetch } = useTicketNote(ticket.id, canRead);
  const serverIgnoredTheTicket = data !== undefined && data.meta.total > 1;
  if (!canRead || serverIgnoredTheTicket || isForbidden(error)) return null;

  const note = data?.data[0];
  let value: ReactNode = TEXTS.none;
  if (note) {
    value = <NoteLink note={note} name={note.issuer_name} />;
  } else if (error) {
    value = <ErrorAlert message={TEXTS.error} onRetry={() => void refetch()} />;
  } else if (!data) {
    value = (
      <>
        <span className="sr-only">{TEXTS.loading}</span>
        <Skeleton className="h-6 w-56 max-w-full" />
      </>
    );
  }
  return (
    <>
      <LabeledValue
        label={TEXTS.label}
        value={
          <div id={lineId} tabIndex={-1} className="outline-none">
            {value}
          </div>
        }
        action={
          canUpdate && renderTieNote && data && !note && !error ? (
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => setTying(true)}
              className="max-md:h-11 max-sm:w-full"
            >
              {TEXTS.tie}
            </Button>
          ) : undefined
        }
      />
      {canUpdate
        ? renderTieNote?.({
            ticket: {
              id: ticket.id,
              code: ticket.scale_code,
              producerId: participantOf(ticket, "producer")?.partner_id ?? null,
            },
            lineId,
            open: tying,
            onOpenChange: setTying,
          })
        : null}
    </>
  );
}

export function TicketNote({ ticket, renderTieNote }: { ticket: Ticket; renderTieNote?: RenderTieNote }) {
  return ticket.direction === "inbound" ? (
    <EntryNote ticket={ticket} renderTieNote={renderTieNote} />
  ) : (
    <SaleNotes ticketId={ticket.id} />
  );
}
