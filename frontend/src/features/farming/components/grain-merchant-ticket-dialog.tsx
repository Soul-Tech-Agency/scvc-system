"use client";

import { useId, useState } from "react";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { ErrorAlert } from "@/components/shared/error-state";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { PERIOD_RANGE_ERROR, addDays, isPeriodRangeValid, todayInBrasilia } from "@/lib/period";
import { formatQuantity } from "@/lib/units";
import { useReturnFocus } from "@/lib/use-return-focus";
import { isCalendarDate } from "@/lib/validators";

import { useGrainMerchantTickets, type GrainMerchantTicket, type GrainMerchantTickets } from "../api/harvest-records";
import { ticketRemainder, type TicketRemainder } from "../lib/ticket-remainder";
import type { ChosenTicket } from "../schemas/harvest-record-schema";
import { harvestFieldName, harvestSeasonName } from "./harvest-record-parts";

export const TICKET_DIALOG_TEXTS = {
  open: "Escolher ticket da cerealista",
  title: "Escolher ticket da cerealista",
  description:
    "São os tickets de entrada da fazenda na cerealista vinculada. Escolher um preenche a data, o código e o peso que falta dele. Nada é salvo antes de você confirmar.",
  from: "Pesado de",
  until: "até",
  loading: "Carregando os tickets…",
  notLinked: "Nenhuma cerealista está vinculada a esta fazenda.",
  forbidden: "Você não tem permissão para ver os tickets desta cerealista. Peça ao dono da cerealista, ou preencha a colheita à mão.",
  partnerRemoved: "O cadastro da fazenda nesta cerealista foi removido.",
  documentMismatch: "O cadastro da fazenda nesta cerealista está com outro documento.",
  empty: "Nenhum ticket neste período.",
  more: "Mostramos só os 100 mais novos. Diminua o período para ver os outros.",
  used: "Já está em outra colheita",
};

const DEFAULT_DAYS = 30;

export function ticketUseText(use: GrainMerchantTicket["uses"][number]): string {
  return [
    `Já usado: líquido ${formatQuantity(use.net_grams, "kg")}`,
    `final ${formatQuantity(use.final_grams, "kg")}`,
    `colheita de ${formatCalendarDate(use.harvested_on)}`,
    harvestFieldName(use),
    harvestSeasonName(use),
  ].join(" · ");
}

function MerchantSection({
  merchant,
  recordId,
  onChoose,
}: {
  merchant: GrainMerchantTickets;
  recordId?: string;
  onChoose: (ticket: GrainMerchantTicket) => void;
}) {
  const headingId = useId();
  const note =
    merchant.access === "forbidden"
      ? TICKET_DIALOG_TEXTS.forbidden
      : merchant.access === "partner_removed"
        ? TICKET_DIALOG_TEXTS.partnerRemoved
        : merchant.access === "document_mismatch"
          ? TICKET_DIALOG_TEXTS.documentMismatch
          : merchant.tickets.length === 0
            ? TICKET_DIALOG_TEXTS.empty
            : merchant.more
              ? TICKET_DIALOG_TEXTS.more
              : null;
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-2">
      <h3 id={headingId} className="font-semibold wrap-anywhere">
        {merchant.grain_merchant_name}
      </h3>
      {note ? <p className="text-sm text-muted-foreground">{note}</p> : null}
      {merchant.tickets.length > 0 ? (
        <ul className="flex flex-col gap-2">
          {merchant.tickets.map((ticket) => (
            <li key={ticket.id}>
              <Button
                type="button"
                variant="outline"
                className="h-auto min-h-11 w-full flex-col items-start gap-0.5 py-2 text-left whitespace-normal tabular-nums"
                onClick={() => onChoose(ticket)}
              >
                <span className="wrap-anywhere">
                  {[`Ticket ${ticket.code}`, formatCalendarDate(ticket.weighed_on), ticket.product_name]
                    .filter(Boolean)
                    .join(" · ")}
                </span>
                <span className="text-sm font-normal">
                  {`Líquido ${formatQuantity(ticket.net_grams, "kg")} · Final ${formatQuantity(ticket.final_grams, "kg")}`}
                </span>
                {ticketRemainder(ticket, recordId).uses.map((use) => (
                  <span key={use.harvest_record_id} className="text-sm font-normal wrap-anywhere text-warning">
                    {ticketUseText(use)}
                  </span>
                ))}
                {ticket.used && ticket.uses.length === 0 ? (
                  <span className="text-sm font-normal text-warning">{TICKET_DIALOG_TEXTS.used}</span>
                ) : null}
              </Button>
            </li>
          ))}
        </ul>
      ) : null}
    </section>
  );
}

type Choose = (ticket: ChosenTicket, remainder: TicketRemainder) => void;

function TicketPicker({ recordId, onChoose }: { recordId?: string; onChoose: Choose }) {
  const id = useId();
  const [until, setUntil] = useState(() => todayInBrasilia());
  const [from, setFrom] = useState(() => addDays(until, -DEFAULT_DAYS));
  const complete = isCalendarDate(from) && isCalendarDate(until);
  const inverted = complete && !isPeriodRangeValid(from, until);
  const found = useGrainMerchantTickets({ weighed_from: from, weighed_to: until }, complete && !inverted);
  return (
    <div className="flex flex-col gap-4">
      <div className="grid grid-cols-1 gap-4 *:min-w-0 sm:grid-cols-2">
        <div className="flex flex-col gap-2">
          <Label htmlFor={`${id}-from`}>{TICKET_DIALOG_TEXTS.from}</Label>
          <DateInput id={`${id}-from`} value={from} onChange={setFrom} />
        </div>
        <div className="flex flex-col gap-2">
          <Label htmlFor={`${id}-until`}>{TICKET_DIALOG_TEXTS.until}</Label>
          <DateInput
            id={`${id}-until`}
            value={until}
            onChange={setUntil}
            aria-invalid={inverted}
            aria-describedby={inverted ? `${id}-error` : undefined}
          />
        </div>
      </div>
      {inverted ? (
        <p id={`${id}-error`} role="alert" className="text-sm text-destructive">
          {PERIOD_RANGE_ERROR}
        </p>
      ) : null}
      {found.isError ? (
        <ErrorAlert message={errorMessage(found.error)} onRetry={() => void found.refetch()} />
      ) : found.isLoading ? (
        <div role="status">
          <span className="sr-only">{TICKET_DIALOG_TEXTS.loading}</span>
          <Skeleton className="h-24" />
        </div>
      ) : found.data?.length === 0 ? (
        <p className="text-sm text-muted-foreground">{TICKET_DIALOG_TEXTS.notLinked}</p>
      ) : (
        found.data?.map((merchant) => (
          <MerchantSection
            key={merchant.grain_merchant_id}
            merchant={merchant}
            recordId={recordId}
            onChoose={(ticket) =>
              onChoose(
                {
                  grain_merchant_id: merchant.grain_merchant_id,
                  grain_merchant_name: merchant.grain_merchant_name,
                  id: ticket.id,
                  code: ticket.code,
                  weighed_on: ticket.weighed_on,
                  net_grams: ticket.net_grams,
                  final_grams: ticket.final_grams,
                },
                ticketRemainder(ticket, recordId),
              )
            }
          />
        ))
      )}
    </div>
  );
}

export function GrainMerchantTicketDialog({
  open,
  recordId,
  onOpenChange,
  onChoose,
}: {
  open: boolean;
  recordId?: string;
  onOpenChange: (open: boolean) => void;
  onChoose: Choose;
}) {
  const returnFocus = useReturnFocus();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{TICKET_DIALOG_TEXTS.title}</DialogTitle>
          <DialogDescription>{TICKET_DIALOG_TEXTS.description}</DialogDescription>
        </DialogHeader>
        {open ? (
          <TicketPicker
            recordId={recordId}
            onChoose={(ticket, remainder) => {
              onChoose(ticket, remainder);
              onOpenChange(false);
            }}
          />
        ) : null}
        <DialogFooter>
          <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
            {CANCEL_LABEL}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
