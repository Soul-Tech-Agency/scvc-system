"use client";

import { TriangleAlert } from "lucide-react";
import { useRef, useState } from "react";

import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { ApiError, errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatCalendarDate, formatCount, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { TICKETS_PATH } from "@/lib/routes";

import type { DetailedInvoice } from "../api/invoices";
import {
  CHOOSE_ENTRY_TICKET,
  useChosenNote,
  useNoteOfTicket,
  useProducerDocument,
  useReceivedNotes,
  useTieTicket,
} from "../api/note-ticket";
import { invoiceHref, invoiceTitle } from "../lib/invoice-view";
import { hasCode, isNotFound } from "../lib/page-errors";
import { AlertButton, ErrorNotice, RETRY_LABEL } from "./page-parts";
import { TicketWindow, TicketWindowEnd, WindowChoices, focusValue } from "./ticket-window";
import { PurchaseNotice, inputPurchaseOfRefusal } from "./tie-ticket-dialog";

export const TIE_NOTE_TEXTS = {
  title: "Ligar a uma nota",
  notes: "Notas recebidas",
  empty: "Nenhuma nota recebida encontrada.",
  chooseNote: "Escolha uma nota.",
  noteGone: "Esta nota não existe mais. Escolha outra.",
  ticketGone: "Este ticket não é mais um ticket de entrada. Feche esta janela e atualize a página.",
} as const;

type EntryTicket = { id: string; code: string; producerId: string | null };

function explained(error: unknown): unknown {
  const ticketGone = isApiError(error) && error.message === CHOOSE_ENTRY_TICKET;
  if (!ticketGone && !isNotFound(error)) return error;
  const message = ticketGone ? TIE_NOTE_TEXTS.ticketGone : TIE_NOTE_TEXTS.noteGone;
  return new ApiError({ status: 404, code: "not_found", message });
}

function OtherTicketNotice({ other, code }: { other: NonNullable<DetailedInvoice["ticket"]>; code: string }) {
  const name = `ticket ${other.code}`;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>
        <p>
          {"Esta nota já está ligada ao "}
          {other.removed ? name : <TextLink href={`${TICKETS_PATH}/${other.id}`}>{name}</TextLink>}
          {`. Se ligar aqui, ela passa para o ticket ${code}.`}
        </p>
      </AlertDescription>
    </Alert>
  );
}

function TieNoteContent({
  ticket,
  tie,
  onClose,
  onTied,
}: {
  ticket: EntryTicket;
  tie: ReturnType<typeof useTieTicket>;
  onClose: () => void;
  onTied: () => void;
}) {
  const [noteId, setNoteId] = useState<string | null>(null);
  const [missing, setMissing] = useState<string | null>(null);
  const [problem, setProblem] = useState<unknown>(null);
  const producer = useProducerDocument(ticket.producerId);
  const notes = useReceivedNotes(producer.data ?? null, { enabled: !producer.isLoading });
  const note = notes.data?.find((item) => item.id === noteId) ?? null;
  const chosen = useChosenNote(note?.id ?? null);
  const otherTicket = chosen.data?.ticket && chosen.data.ticket.id !== ticket.id ? chosen.data.ticket : null;
  const otherNote = useNoteOfTicket(hasCode(problem, "ticket_has_invoice") ? ticket.id : null).data;

  const link = () => {
    if (!note) {
      setMissing(TIE_NOTE_TEXTS.chooseNote);
      return;
    }
    setProblem(null);
    tie.mutate(
      { note, ticketId: ticket.id },
      {
        onSuccess: () => {
          notify.success(`${invoiceTitle(note)} ligada ao ticket ${ticket.code}.`);
          onTied();
        },
        onError: (error) => {
          if (!isHandledByTheShell(error)) setProblem(explained(error));
        },
      },
    );
  };

  return (
    <>
      <WindowChoices
        query={notes}
        chosenId={note?.id ?? null}
        onChoose={(next) => {
          setNoteId(next);
          setMissing(null);
          setProblem(null);
        }}
        optionOf={(item) => ({
          label: `${invoiceTitle(item)} · ${formatCalendarDate(item.issued_on)}`,
          description: `${item.issuer_name} · ${formatMoney(item.total)}`,
        })}
        countText={(count) => (count === 1 ? "1 nota" : `${formatCount(count)} notas`)}
        label={TIE_NOTE_TEXTS.notes}
        emptyText={TIE_NOTE_TEXTS.empty}
        disabled={tie.isPending}
        below={`${Boolean(problem)} ${otherTicket?.id} ${note?.operation_id}`}
      />
      {otherTicket ? <OtherTicketNotice other={otherTicket} code={ticket.code} /> : null}
      {note?.operation === "purchase" && note.operation_id ? <PurchaseNotice purchaseId={note.operation_id} /> : null}
      {chosen.isError && !chosen.isFetching && !problem ? (
        <ErrorNotice message={errorMessage(chosen.error)}>
          <AlertButton onClick={() => void chosen.refetch()}>{RETRY_LABEL}</AlertButton>
        </ErrorNotice>
      ) : null}
      <TicketWindowEnd
        missing={missing}
        problem={problem}
        problemHelp={
          otherNote ? (
            <TextLink href={invoiceHref(otherNote)}>{`Ver a nota ${otherNote.number}`}</TextLink>
          ) : (
            inputPurchaseOfRefusal(problem)
          )
        }
        pending={tie.isPending}
        disabled={note !== null && (chosen.isFetching || !chosen.isSuccess)}
        onLink={link}
        onClose={onClose}
        onRefresh={() => {
          setProblem(null);
          void chosen.refetch();
        }}
      />
    </>
  );
}

export function TieNoteDialog({
  ticket,
  lineId,
  open,
  onOpenChange,
}: {
  ticket: EntryTicket;
  lineId: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const tie = useTieTicket();
  const tied = useRef(false);
  return (
    <TicketWindow
      title={TIE_NOTE_TEXTS.title}
      description={`Ticket ${ticket.code}`}
      hasSearch={false}
      pending={tie.isPending}
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={(event) => {
        if (!tied.current) return;
        tied.current = false;
        event.preventDefault();
        focusValue(lineId);
      }}
    >
      <TieNoteContent
        ticket={ticket}
        tie={tie}
        onClose={() => onOpenChange(false)}
        onTied={() => {
          tied.current = true;
          onOpenChange(false);
        }}
      />
    </TicketWindow>
  );
}
