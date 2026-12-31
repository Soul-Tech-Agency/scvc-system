"use client";

import { useEffect, useRef, useState } from "react";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { PendingButton } from "@/components/shared/pending-button";
import { ChoiceOption } from "@/components/shared/radio-field";
import { SearchInput } from "@/components/shared/search-input";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup } from "@/components/ui/radio-group";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatCalendarDate, formatCount, formatDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import type { Invoice } from "@/lib/records/invoices";
import { formatQuantity, formatWeightKg } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useExitTickets, useNoteBuyer, useTicketSales, type ExitTicket } from "../api/exit-tickets";
import { useLinkInvoice } from "../api/invoices";
import { invoiceTitle } from "../lib/invoice-view";
import { DETAIL_TEXTS, LINK_VALUE_ID } from "./invoice-details";
import { AlertButton, BlocksSkeleton, ErrorNotice, REFRESH_LABEL, RETRY_LABEL } from "./page-parts";

export const LINK_TICKET_TEXTS = {
  search: "Buscar por placa ou código",
  tickets: "Tickets de saída",
  empty: "Nenhum ticket de saída encontrado.",
  loadMore: "Carregar mais",
  loadingMore: "Carregando…",
  noBuyer: "Sem comprador",
  noHarvest: "Sem safra",
  harvest: "De qual safra?",
  chooseTicket: "Escolha um ticket.",
  chooseHarvest: "Escolha a safra.",
  noSale: "Este ticket não tem venda.",
  notPosted: "Este ticket ainda não tem venda: falta lançar o ticket no estoque.",
  notApproved: "Este ticket ainda não tem venda: falta aprovar o ticket manual.",
  link: "Ligar a nota",
  linking: "Ligando…",
} as const;

const NOT_POSTED: readonly ExitTicket["stock_status"][] = ["awaiting_links", "requested", "rejected"];
const NOT_APPROVED: readonly ExitTicket["stock_rejection"][] = ["awaiting_approval", "approval_refused"];
const REFUSED: readonly number[] = [403, 404, 409, 422];

function participantOf(ticket: ExitTicket, type: "customer" | "producer") {
  return ticket.participants.find((item) => item.partner_type === type);
}

function ticketOption(ticket: ExitTicket) {
  const buyer = participantOf(ticket, "customer");
  const name = buyer?.partner_name ?? buyer?.name ?? LINK_TICKET_TEXTS.noBuyer;
  return {
    value: ticket.id,
    label: `Ticket ${ticket.scale_code} · ${formatDate(ticket.second_weighing_at)}`,
    description: `${name} · ${formatWeightKg(ticket.final_weight_kg)}`,
  };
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
  const list = useRef<HTMLDivElement>(null);
  const firstNew = useRef<number | null>(null);
  const [search, setSearch] = useState("");
  const [ticketId, setTicketId] = useState<string | null>(null);
  const [saleId, setSaleId] = useState<string | null>(null);
  const [missing, setMissing] = useState<string | null>(null);
  const [problem, setProblem] = useState<unknown>(null);
  const buyer = useNoteBuyer(invoice.recipient_document);
  const exits = useExitTickets(buyer.data ?? null, search, { enabled: !buyer.isLoading });
  const tickets = exits.data ?? [];
  const ticket = tickets.find((item) => item.id === ticketId) ?? null;
  const sales = useTicketSales(ticket?.id ?? null);
  const options = sales.data ?? [];
  const sale = (options.length === 1 ? options[0] : options.find((item) => item.id === saleId)) ?? null;
  const empty = exits.isSuccess && tickets.length === 0;
  const noSale = ticket !== null && sales.isSuccess && options.length === 0;
  const asksHarvest = options.length > 1;
  const pending = update.isPending;

  useEffect(() => {
    list.current
      ?.querySelector("[aria-checked='true']")
      ?.closest("label")
      ?.scrollIntoView({ block: "nearest" });
  }, [noSale, asksHarvest]);

  useEffect(() => {
    const index = firstNew.current;
    if (index === null || tickets.length <= index) return;
    firstNew.current = null;
    if (document.activeElement instanceof HTMLInputElement) return;
    list.current?.querySelectorAll<HTMLElement>("[role='radio']")[index]?.focus();
  }, [tickets.length]);

  const choose = (next: string | null) => {
    setTicketId(next);
    setSaleId(null);
    setMissing(null);
    setProblem(null);
  };

  const link = () => {
    if (!ticket || !sale) {
      setMissing(ticket ? LINK_TICKET_TEXTS.chooseHarvest : LINK_TICKET_TEXTS.chooseTicket);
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
      <SearchInput
        value={search}
        onSearch={(value) => {
          if (value !== search) choose(null);
          firstNew.current = null;
          setSearch(value);
        }}
        label={LINK_TICKET_TEXTS.search}
        placeholder={LINK_TICKET_TEXTS.search}
        className="md:w-full xl:w-full"
      />
      <p role="status" className={empty ? "text-sm text-muted-foreground" : "sr-only"}>
        {empty
          ? LINK_TICKET_TEXTS.empty
          : exits.isSuccess
            ? tickets.length === 1
              ? "1 ticket"
              : `${formatCount(tickets.length)} tickets`
            : null}
      </p>
      {exits.isLoadingError ? (
        <ErrorNotice message={errorMessage(exits.error)}>
          <AlertButton onClick={() => void exits.refetch()}>{RETRY_LABEL}</AlertButton>
        </ErrorNotice>
      ) : null}
      {exits.isPending ? <BlocksSkeleton blocks={3} /> : null}
      {tickets.length > 0 ? (
        <div ref={list} className="-mx-6 flex min-h-24 flex-col gap-2 overflow-y-auto px-6 py-1">
          <RadioGroup
            value={ticket?.id ?? ""}
            onValueChange={choose}
            disabled={pending}
            aria-label={LINK_TICKET_TEXTS.tickets}
            className="gap-2"
          >
            {tickets.map((item) => (
              <ChoiceOption key={item.id} option={ticketOption(item)} />
            ))}
          </RadioGroup>
          {exits.isFetchNextPageError ? <ErrorNotice message={errorMessage(exits.error)} /> : null}
          {exits.hasNextPage ? (
            <PendingButton
              type="button"
              variant="outline"
              pending={exits.isFetchingNextPage}
              pendingLabel={LINK_TICKET_TEXTS.loadingMore}
              onClick={() => {
                firstNew.current = tickets.length;
                void exits.fetchNextPage();
              }}
              className="max-md:h-11"
            >
              {LINK_TICKET_TEXTS.loadMore}
            </PendingButton>
          ) : null}
        </div>
      ) : null}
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
      {missing ? (
        <p role="alert" className="text-sm text-destructive">
          {missing}
        </p>
      ) : null}
      {problem ? (
        <ErrorNotice message={errorMessage(problem)}>
          {isApiError(problem) && problem.status === 409 ? (
            <AlertButton onClick={onRefresh}>{REFRESH_LABEL}</AlertButton>
          ) : null}
        </ErrorNotice>
      ) : null}
      <DialogFooter>
        <Button type="button" variant="outline" disabled={pending} onClick={onClose}>
          {CANCEL_LABEL}
        </Button>
        <PendingButton
          type="button"
          pending={pending}
          pendingLabel={LINK_TICKET_TEXTS.linking}
          disabled={
            (ticket !== null && (!sales.isSuccess || noSale)) ||
            (isApiError(problem) && REFUSED.includes(problem.status))
          }
          onClick={link}
        >
          {LINK_TICKET_TEXTS.link}
        </PendingButton>
      </DialogFooter>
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
  const isTouch = useMediaQuery("(pointer: coarse)");
  const linked = useRef(false);
  const returnFocus = useReturnFocus((event) => {
    if (!linked.current && !invoice.operation_id) return;
    linked.current = false;
    event.preventDefault();
    const value = document.getElementById(LINK_VALUE_ID);
    (value?.querySelector("a") ?? value)?.focus();
  });
  const pending = update.isPending;
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <DialogContent
        showCloseButton={!pending}
        className="flex flex-col gap-4 sm:max-w-lg"
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          if (!isTouch) return;
          event.preventDefault();
          if (event.currentTarget instanceof HTMLElement) event.currentTarget.focus();
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{DETAIL_TEXTS.linkTicket}</DialogTitle>
          <DialogDescription className="tabular-nums">
            {`${invoiceTitle(invoice)} · ${formatCalendarDate(invoice.issued_on)} · ${formatMoney(invoice.total)}`}
          </DialogDescription>
        </DialogHeader>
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
      </DialogContent>
    </Dialog>
  );
}
