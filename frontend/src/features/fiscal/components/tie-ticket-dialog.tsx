"use client";

import { useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useNotePartner, useTicketsOf, type ExitTicket } from "../api/exit-tickets";
import type { DetailedInvoice } from "../api/invoices";
import { CHOOSE_ENTRY_TICKET, useNoteOfTicket, useTieTicket } from "../api/note-ticket";
import { useOperation } from "../api/operations";
import { invoiceHref, noteSummary } from "../lib/invoice-view";
import { OPERATION_SEE_LABELS, operationHref } from "../lib/labels";
import { hasCode, isNotFound } from "../lib/page-errors";
import { TICKET_VALUE_ID } from "./invoice-details";
import { InfoNotice, REFRESH_LABEL } from "./page-parts";
import {
  TICKET_WINDOW_TEXTS,
  TicketChoices,
  TicketWindow,
  TicketWindowEnd,
  focusValue,
} from "./ticket-window";

export const TIE_TICKET_TEXTS = {
  tickets: "Tickets de entrada",
  empty: "Nenhum ticket de entrada encontrado.",
  noProducer: "Sem produtor",
  ownStock: "Estoque da companhia",
  hasPurchase: "Esta nota já está ligada a uma compra",
  checkLoad: "Confira se o ticket é da mesma carga.",
  untie: "Desligar do ticket",
  untying: "Desligando…",
  untieDescription: "Nenhuma compra, estoque ou conta muda.",
  untied: "Nota desligada do ticket.",
} as const;

function producerOf({ participants }: ExitTicket): string {
  const producer = participants.find((item) => item.partner_type === "producer");
  if (producer?.own_stock) return TIE_TICKET_TEXTS.ownStock;
  return producer?.partner_name ?? producer?.name ?? TIE_TICKET_TEXTS.noProducer;
}

export function PurchaseNotice({ purchaseId }: { purchaseId: string }) {
  const { data: purchase } = useOperation("purchase", purchaseId);
  return (
    <InfoNotice>
      <p>
        {TIE_TICKET_TEXTS.hasPurchase}
        {purchase ? (
          <>
            {": "}
            <TextLink href={operationHref("purchase", purchaseId)}>{purchase.summary}</TextLink>
          </>
        ) : null}
        {`. ${TIE_TICKET_TEXTS.checkLoad}`}
      </p>
    </InfoNotice>
  );
}

export function inputPurchaseOfRefusal(problem: unknown) {
  if (!isApiError(problem) || problem.code !== "invoice_has_purchase") return null;
  const { input_purchase_id: id } = problem.details;
  return typeof id === "string" ? (
    <TextLink href={operationHref("input_purchase", id)}>{OPERATION_SEE_LABELS.purchase}</TextLink>
  ) : null;
}

function TieTicketContent({
  invoice,
  tie,
  onClose,
  onTied,
  onRefresh,
}: {
  invoice: DetailedInvoice;
  tie: ReturnType<typeof useTieTicket>;
  onClose: () => void;
  onTied: () => void;
  onRefresh: () => void;
}) {
  const [search, setSearch] = useState("");
  const [ticketId, setTicketId] = useState<string | null>(null);
  const [missing, setMissing] = useState<string | null>(null);
  const [problem, setProblem] = useState<unknown>(null);
  const issuer = useNotePartner(invoice.issuer_document);
  const entries = useTicketsOf("inbound", issuer.data ?? null, search, { enabled: !issuer.isLoading });
  const ticket = entries.data?.find((item) => item.id === ticketId) ?? null;
  const other = useNoteOfTicket(hasCode(problem, "ticket_has_invoice") ? ticketId : null).data;

  const link = () => {
    if (!ticket) {
      setMissing(TICKET_WINDOW_TEXTS.chooseTicket);
      return;
    }
    setProblem(null);
    tie.mutate(
      { note: invoice, ticketId: ticket.id },
      {
        onSuccess: () => {
          notify.success(`Nota ligada ao ticket ${ticket.scale_code}.`);
          onTied();
        },
        onError: (error) => {
          if (isHandledByTheShell(error)) return;
          setProblem(error);
          if (isApiError(error) && error.message === CHOOSE_ENTRY_TICKET) void entries.refetch();
        },
      },
    );
  };

  return (
    <>
      <TicketChoices
        query={entries}
        search={search}
        onSearch={setSearch}
        chosenId={ticket?.id ?? null}
        onChoose={(next) => {
          setTicketId(next);
          setMissing(null);
          setProblem(null);
        }}
        nameOf={producerOf}
        label={TIE_TICKET_TEXTS.tickets}
        emptyText={TIE_TICKET_TEXTS.empty}
        disabled={tie.isPending}
        below={problem ? "problem" : ""}
      />
      {invoice.operation === "purchase" && invoice.operation_id ? (
        <PurchaseNotice purchaseId={invoice.operation_id} />
      ) : null}
      <TicketWindowEnd
        missing={missing}
        problem={problem}
        problemHelp={
          other ? (
            <TextLink href={invoiceHref(other)}>{`Ver a nota ${other.number}`}</TextLink>
          ) : (
            inputPurchaseOfRefusal(problem)
          )
        }
        pending={tie.isPending}
        onLink={link}
        onClose={onClose}
        onRefresh={onRefresh}
      />
    </>
  );
}

export function TieTicketDialog({
  invoice,
  open,
  onOpenChange,
  onRefresh,
}: {
  invoice: DetailedInvoice;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => void;
}) {
  const tie = useTieTicket();
  const done = useRef(false);
  const current = invoice.ticket ? ` · ligada ao ticket ${invoice.ticket.code}` : "";
  const finish = () => {
    done.current = true;
    onOpenChange(false);
  };
  return (
    <TicketWindow
      description={`${noteSummary(invoice)}${current}`}
      pending={tie.isPending}
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={(event) => {
        if (!done.current) return;
        done.current = false;
        event.preventDefault();
        focusValue(TICKET_VALUE_ID);
      }}
    >
      <TieTicketContent
        invoice={invoice}
        tie={tie}
        onClose={() => onOpenChange(false)}
        onTied={finish}
        onRefresh={() => {
          finish();
          onRefresh();
        }}
      />
    </TicketWindow>
  );
}

export function UntieTicketDialog({
  invoice,
  code,
  open,
  onOpenChange,
  onRefresh,
}: {
  invoice: DetailedInvoice;
  code: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => void;
}) {
  const tie = useTieTicket();
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={`Desligar a nota do ticket ${code}?`}
      description={TIE_TICKET_TEXTS.untieDescription}
      confirmLabel={TIE_TICKET_TEXTS.untie}
      pendingLabel={TIE_TICKET_TEXTS.untying}
      variant="default"
      blockingCodes={{
        period_closed: null,
        conflict: (
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="mt-2 text-foreground max-md:h-11"
            onClick={() => {
              onRefresh();
              onOpenChange(false);
            }}
          >
            {REFRESH_LABEL}
          </Button>
        ),
      }}
      onConfirm={async () => {
        await tie.mutateAsync({ note: invoice, ticketId: null });
        notify.success(TIE_TICKET_TEXTS.untied);
      }}
      onError={(error) => {
        if (isNotFound(error)) onRefresh();
      }}
    />
  );
}
