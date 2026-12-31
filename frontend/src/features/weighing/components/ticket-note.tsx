"use client";

import type { ReactNode } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { HomologationBadge, InvoiceStatusBadge } from "@/components/shared/invoice-badges";
import { LabeledValue } from "@/components/shared/labeled-value";
import { TextLink } from "@/components/shared/text-link";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { formatMoney } from "@/lib/formatters";
import { isHomologation, issueStatusOf, type Invoice } from "@/lib/records/invoices";

import { useSaleNotes, useTicketNote } from "../api/ticket-note";
import type { Ticket } from "../api/tickets";
import { isForbidden } from "../lib/page-errors";

const TEXTS = {
  label: "Nota",
  none: "Nenhuma nota ligada a este ticket.",
  loading: "Carregando…",
  error: "Não foi possível carregar a nota deste ticket.",
  saleError: "Não foi possível carregar a nota da venda deste ticket.",
};

function NoteLink({ note, name }: { note: Invoice; name: string | null }) {
  return (
    <TextLink href={`/fiscal/notas/${note.id}`} className="tabular-nums">
      {[`Nota ${note.number}`, name, formatMoney(note.total)].filter(Boolean).join(" · ")}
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
            <NoteLink note={note} name={note.recipient_name} />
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

function EntryNote({ ticketId }: { ticketId: string }) {
  const canRead = useCan("invoice:read");
  const { data, error, refetch } = useTicketNote(ticketId, canRead);
  const serverIgnoredTheTicket = data !== undefined && data.meta.total > 1;
  if (!canRead || serverIgnoredTheTicket || isForbidden(error)) return null;

  const note = data?.data[0];
  let value: ReactNode = TEXTS.none;
  if (note) {
    value = <NoteLink note={note} name={note.issuer_name} />;
  } else if (!data) {
    value = error ? (
      <ErrorAlert message={TEXTS.error} onRetry={() => void refetch()} />
    ) : (
      <>
        <span className="sr-only">{TEXTS.loading}</span>
        <Skeleton className="h-6 w-56 max-w-full" />
      </>
    );
  }
  return <LabeledValue label={TEXTS.label} value={value} />;
}

export function TicketNote({ ticket }: { ticket: Ticket }) {
  return ticket.direction === "inbound" ? <EntryNote ticketId={ticket.id} /> : <SaleNotes ticketId={ticket.id} />;
}
