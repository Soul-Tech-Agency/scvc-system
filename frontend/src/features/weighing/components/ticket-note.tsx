"use client";

import type { ReactNode } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { LabeledValue } from "@/components/shared/labeled-value";
import { TextLink } from "@/components/shared/text-link";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { formatMoney } from "@/lib/formatters";

import { useTicketNote } from "../api/ticket-note";
import type { Ticket } from "../api/tickets";
import { isForbidden } from "../lib/page-errors";

const TEXTS = {
  label: "Nota",
  none: "Nenhuma nota ligada a este ticket.",
  loading: "Carregando…",
  error: "Não foi possível carregar a nota deste ticket.",
};

export function TicketNote({ ticket }: { ticket: Ticket }) {
  const canRead = useCan("invoice:read");
  const applies = canRead && ticket.direction === "inbound";
  const { data, error, refetch } = useTicketNote(ticket.id, applies);
  const serverIgnoredTheTicket = data !== undefined && data.meta.total > 1;
  if (!applies || serverIgnoredTheTicket || isForbidden(error)) return null;

  const note = data?.data[0];
  let value: ReactNode = TEXTS.none;
  if (note) {
    value = (
      <TextLink href={`/fiscal/notas/${note.id}`} className="tabular-nums">
        {`Nota ${note.number} · ${note.issuer_name} · ${formatMoney(note.total)}`}
      </TextLink>
    );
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
