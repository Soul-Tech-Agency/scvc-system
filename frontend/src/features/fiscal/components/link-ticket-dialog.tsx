"use client";

import { useRef, useState } from "react";

import { ChoiceOption } from "@/components/shared/radio-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup } from "@/components/ui/radio-group";
import { errorMessage, isHandledByTheShell } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import type { Invoice } from "@/lib/records/invoices";
import { formatQuantity } from "@/lib/units";

import { useNotePartner, useTicketSales, useTicketsOf, type ExitTicket } from "../api/exit-tickets";
import { useLinkInvoice } from "../api/invoices";
import { invoiceTitle, noteSummary } from "../lib/invoice-view";
import { LINK_VALUE_ID } from "./invoice-details";
import { AlertButton, ErrorNotice, RETRY_LABEL } from "./page-parts";
import {
  TICKET_WINDOW_TEXTS,
  TicketChoices,
  TicketWindow,
  TicketWindowEnd,
  focusValue,
} from "./ticket-window";

export const LINK_TICKET_TEXTS = {
  tickets: "Tickets de saída",
  empty: "Nenhum ticket de saída encontrado.",
  noBuyer: "Sem comprador",
  noHarvest: "Sem safra",
  harvest: "De qual safra?",
  chooseHarvest: "Escolha a safra.",
  noSale: "Este ticket não tem venda.",
  notPosted: "Este ticket ainda não tem venda: falta lançar o ticket no estoque.",
  notApproved: "Este ticket ainda não tem venda: falta aprovar o ticket manual.",
} as const;

const NOT_POSTED: readonly ExitTicket["stock_status"][] = ["awaiting_links", "requested", "rejected"];
const NOT_APPROVED: readonly ExitTicket["stock_rejection"][] = ["awaiting_approval", "approval_refused"];

function participantOf(ticket: ExitTicket, type: "customer" | "producer") {
  return ticket.participants.find((item) => item.partner_type === type);
}

function buyerOf(ticket: ExitTicket): string {
  const buyer = participantOf(ticket, "customer");
  return buyer?.partner_name ?? buyer?.name ?? LINK_TICKET_TEXTS.noBuyer;
}

function withoutSaleText(ticket: ExitTicket): string {
  const owner = participantOf(ticket, "producer");
  const name = owner?.own_stock === false ? (owner.partner_name ?? owner.name) : null;
  if (name) return `Este ticket não tem venda: a carga é de ${name}.`;
  if (NOT_APPROVED.includes(ticket.stock_rejection)) return LINK_TICKET_TEXTS.notApproved;
  return NOT_POSTED.includes(ticket.stock_status) ? LINK_TICKET_TEXTS.notPosted : LINK_TICKET_TEXTS.noSale;
}

function LinkTicketContent({
  invoice,
  update,
  onClose,
  onLinked,
  onRefresh,
}: {
  invoice: Invoice;
  update: ReturnType<typeof useLinkInvoice>;
  onClose: () => void;
  onLinked: () => void;
  onRefresh: () => void;
}) {
  const [search, setSearch] = useState("");
  const [ticketId, setTicketId] = useState<string | null>(null);
  const [saleId, setSaleId] = useState<string | null>(null);
  const [missing, setMissing] = useState<string | null>(null);
  const [problem, setProblem] = useState<unknown>(null);
  const buyer = useNotePartner(invoice.recipient_document);
  const exits = useTicketsOf("outbound", buyer.data ?? null, search, { enabled: !buyer.isLoading });
  const tickets = exits.data ?? [];
  const ticket = tickets.find((item) => item.id === ticketId) ?? null;
  const sales = useTicketSales(ticket?.id ?? null);
  const options = sales.data ?? [];
  const sale = (options.length === 1 ? options[0] : options.find((item) => item.id === saleId)) ?? null;
  const noSale = ticket !== null && sales.isSuccess && options.length === 0;
  const asksHarvest = options.length > 1;
  const pending = update.isPending;

  const choose = (next: string | null) => {
    setTicketId(next);
    setSaleId(null);
    setMissing(null);
    setProblem(null);
  };

  const link = () => {
    if (!ticket || !sale) {
      setMissing(ticket ? LINK_TICKET_TEXTS.chooseHarvest : TICKET_WINDOW_TEXTS.chooseTicket);
      return;
    }
    setProblem(null);
    update.mutate(
      { operation: "sale", operation_id: sale.id },
      {
        onSuccess: () => {
          notify.success(`${invoiceTitle(invoice)} ligada à venda do ticket ${ticket.scale_code}.`);
          onLinked();
        },
        onError: (error) => {
          if (!isHandledByTheShell(error)) setProblem(error);
        },
      },
    );
  };

  return (
    <>
      <TicketChoices
        query={exits}
        search={search}
        onSearch={setSearch}
        chosenId={ticket?.id ?? null}
        onChoose={choose}
        nameOf={buyerOf}
        label={LINK_TICKET_TEXTS.tickets}
        emptyText={LINK_TICKET_TEXTS.empty}
        disabled={pending}
        below={`${noSale} ${asksHarvest}`}
      />
      <p role="status" className={noSale ? "text-sm" : "sr-only"}>
        {noSale ? withoutSaleText(ticket) : asksHarvest ? LINK_TICKET_TEXTS.harvest : null}
      </p>
      {sales.isError ? (
        <ErrorNotice message={errorMessage(sales.error)}>
          <AlertButton onClick={() => void sales.refetch()}>{RETRY_LABEL}</AlertButton>
        </ErrorNotice>
      ) : null}
      {asksHarvest ? (
        <FieldSet className="min-w-0 gap-0">
          <FieldLegend variant="label">{LINK_TICKET_TEXTS.harvest}</FieldLegend>
          <RadioGroup
            value={saleId ?? ""}
            onValueChange={(next) => {
              setSaleId(next);
              setMissing(null);
              setProblem(null);
            }}
            disabled={pending}
            aria-label={LINK_TICKET_TEXTS.harvest}
            className="gap-2"
          >
            {options.map((item) => (
              <ChoiceOption
                key={item.id}
                option={{
                  value: item.id,
                  label: `${item.harvest_name ?? LINK_TICKET_TEXTS.noHarvest}, ${formatQuantity(item.quantity, "sc")}`,
                }}
              />
            ))}
          </RadioGroup>
        </FieldSet>
      ) : null}
      <TicketWindowEnd
        missing={missing}
        problem={problem}
        pending={pending}
        disabled={ticket !== null && (!sales.isSuccess || noSale)}
        onLink={link}
        onClose={onClose}
        onRefresh={onRefresh}
      />
    </>
  );
}

export function LinkTicketDialog({
  invoice,
  open,
  onOpenChange,
  onRefresh,
}: {
  invoice: Invoice;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => void;
}) {
  const update = useLinkInvoice(invoice.id);
  const linked = useRef(false);
  return (
    <TicketWindow
      description={noteSummary(invoice)}
      pending={update.isPending}
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={(event) => {
        if (!linked.current && !invoice.operation_id) return;
        linked.current = false;
        event.preventDefault();
        focusValue(LINK_VALUE_ID);
      }}
    >
      <LinkTicketContent
        invoice={invoice}
        update={update}
        onClose={() => onOpenChange(false)}
        onLinked={() => {
          linked.current = true;
          onOpenChange(false);
        }}
        onRefresh={() => {
          onOpenChange(false);
          onRefresh();
        }}
      />
    </TicketWindow>
  );
}
