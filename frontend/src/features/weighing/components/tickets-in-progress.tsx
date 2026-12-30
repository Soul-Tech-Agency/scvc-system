"use client";

import { TriangleAlert } from "lucide-react";
import { useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { DateTime, Quantity } from "@/components/shared/formatted-values";
import { Button } from "@/components/ui/button";
import { formatCount } from "@/lib/formatters";
import { useMediaQuery } from "@/lib/use-media-query";

import { useOpenTickets, type OpenTicket } from "../api/open-tickets";
import { isForbidden } from "../lib/page-errors";
import { DirectionBadge } from "./ticket-badges";

export const IN_PROGRESS_TITLE = "Em andamento na balança";
export const IN_PROGRESS_DESCRIPTION = "Ainda não terminaram a pesagem e não entram no estoque.";
export const NONE_TEXT = "Nenhum ticket em andamento.";
export const LOAD_FAILED_TEXT = "Não foi possível carregar os tickets em andamento.";
export const REFRESH_FAILED_TEXT = "Não foi possível atualizar.";
const OLD_REPORT_AFTER = 10 * 60_000;
const SHOWN_ON_PHONE = 3;
const HEADING_ID = "tickets-em-andamento";
const LIST_ID = "lista-de-tickets-em-andamento";
const SITUATION_TEXT: Readonly<Record<OpenTicket["situation"], string>> = {
  weighing: "Pesando",
  awaiting_final_weight: "Aguardando o peso final",
};

function isOldReport(reportedAt: string, readAt: number): boolean {
  return readAt - Date.parse(reportedAt) > OLD_REPORT_AFTER;
}

function OldReport({ reportedAt }: { reportedAt: string }) {
  return (
    <span className="flex items-center gap-2 text-sm">
      <TriangleAlert aria-hidden="true" className="size-4 shrink-0 text-warning" />
      <span>
        Atualizado pela balança em <DateTime value={reportedAt} />
      </span>
    </span>
  );
}

function OpenTicketItem({ ticket, showScale, readAt }: { ticket: OpenTicket; showScale: boolean; readAt: number }) {
  const partner = ticket.producer_name ?? ticket.customer_name;
  return (
    <li className="flex flex-col gap-1 py-3 text-sm">
      <span className="flex flex-wrap items-center gap-x-4 gap-y-1">
        <span className="font-medium">{ticket.scale_code ?? "Sem número"}</span>
        {ticket.direction ? <DirectionBadge direction={ticket.direction} /> : null}
        {ticket.product_name ? <span className="wrap-anywhere">{ticket.product_name}</span> : null}
        {partner ? <span className="wrap-anywhere">{partner}</span> : null}
        {ticket.tractor_plate ? <span>{ticket.tractor_plate}</span> : null}
        {ticket.gross_weight_kg ? (
          <span>
            Bruto <Quantity value={ticket.gross_weight_kg} unit="kg" base="kg" layout="inline" />
          </span>
        ) : null}
        {ticket.tare_weight_kg ? (
          <span>
            Tara <Quantity value={ticket.tare_weight_kg} unit="kg" base="kg" layout="inline" />
          </span>
        ) : null}
      </span>
      <span className="text-muted-foreground">
        {SITUATION_TEXT[ticket.situation]}
        {ticket.first_weighing_at ? (
          <>
            {" · primeira pesagem "}
            <DateTime value={ticket.first_weighing_at} />
          </>
        ) : null}
        {showScale ? ` · ${ticket.scale_name}` : null}
      </span>
      {isOldReport(ticket.reported_at, readAt) ? <OldReport reportedAt={ticket.reported_at} /> : null}
    </li>
  );
}

export function TicketsInProgress({ showScale }: { showScale: boolean }) {
  const { data, error, dataUpdatedAt, errorUpdatedAt, refetch } = useOpenTickets();
  const isPhone = !useMediaQuery("(min-width: 768px)", true);
  const [showsAll, setShowsAll] = useState(false);

  if (isForbidden(error)) return null;
  if (data ? !data.last_reported_at : errorUpdatedAt === 0) return null;

  const total = data?.meta.total ?? 0;
  const received = data?.data ?? [];
  const folds = isPhone && received.length > SHOWN_ON_PHONE;
  const shown = folds && !showsAll ? received.slice(0, SHOWN_ON_PHONE) : received;
  const readAt = Math.max(dataUpdatedAt, errorUpdatedAt);
  const lastReport = data?.last_reported_at;
  const retry = () => void refetch();

  return (
    <section aria-labelledby={HEADING_ID} className="mb-4 flex flex-col gap-1 rounded-lg border p-4">
      <h2 id={HEADING_ID} className="font-semibold">
        {total > 0 ? `${IN_PROGRESS_TITLE} (${formatCount(total)})` : IN_PROGRESS_TITLE}
      </h2>
      {data ? null : <ErrorAlert message={LOAD_FAILED_TEXT} onRetry={retry} />}
      {total > 0 ? <p className="text-sm text-muted-foreground">{IN_PROGRESS_DESCRIPTION}</p> : null}
      {total === 0 && lastReport ? (
        isOldReport(lastReport, readAt) ? (
          <OldReport reportedAt={lastReport} />
        ) : (
          <p className="text-sm text-muted-foreground">{NONE_TEXT}</p>
        )
      ) : null}
      {data && error ? <ErrorAlert message={REFRESH_FAILED_TEXT} onRetry={retry} /> : null}
      {shown.length > 0 ? (
        <ul id={LIST_ID} className="divide-y">
          {shown.map((ticket) => (
            <OpenTicketItem
              key={`${ticket.scale_id}:${ticket.external_id}`}
              ticket={ticket}
              showScale={showScale}
              readAt={readAt}
            />
          ))}
        </ul>
      ) : null}
      {folds ? (
        <Button
          type="button"
          variant="outline"
          aria-expanded={showsAll}
          aria-controls={LIST_ID}
          onClick={() => setShowsAll(!showsAll)}
        >
          {showsAll ? "Ver menos" : `Ver todos (${formatCount(total)})`}
        </Button>
      ) : null}
      {total > received.length && (showsAll || !folds) ? (
        <p className="text-sm text-muted-foreground">{`Mostrando ${formatCount(received.length)} de ${formatCount(total)}.`}</p>
      ) : null}
    </section>
  );
}
