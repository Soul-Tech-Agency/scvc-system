"use client";

import { useEffect, useState } from "react";
import { flushSync } from "react-dom";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { formatDateTime } from "@/lib/formatters";
import { onlyWhileShown } from "@/lib/only-while-shown";
import { formatQuantity, kgDecimalToGrams } from "@/lib/units";

import type { Ticket } from "../api/tickets";
import { DIRECTION_LABELS, OWN_STOCK_LABEL, TICKET_ROLE_ORDER, PARTNER_TYPE_LABELS } from "../lib/labels";
import { isManualTicket } from "../lib/manual-ticket";
import { REMOVED_AT_SCALE } from "../lib/scale-removal";
import { SENT_BEFORE_RULE, discountsTotal, isGrainTicket, participantOf, sentBeforeRule } from "../lib/ticket-view";

const PRINTED_ROLES = TICKET_ROLE_ORDER.filter((role) => role === "producer" || role === "customer" || role === "driver");

function usePrinting(): boolean {
  const [printing, setPrinting] = useState(false);
  useEffect(() => {
    const start = () => flushSync(() => setPrinting(true));
    const stop = () => setPrinting(false);
    window.addEventListener("beforeprint", start);
    window.addEventListener("afterprint", stop);
    return () => {
      window.removeEventListener("beforeprint", start);
      window.removeEventListener("afterprint", stop);
    };
  }, []);
  return printing;
}

function weight(value: number | string | null, unit: "kg" | "sc" = "kg"): string {
  const grams = value === null ? null : kgDecimalToGrams(value);
  return grams === null ? "—" : formatQuantity(grams, unit);
}

function taken(grams: number | null): string {
  return grams === null ? "—" : formatQuantity(grams > 0 ? -grams : grams, "kg");
}

function removedMark(status: NonNullable<Ticket["scale_removal"]>["status"] | undefined): string | null {
  if (status === undefined || status === "returned") return null;
  const removed = `Ticket ${REMOVED_AT_SCALE.toLocaleLowerCase("pt-BR")}`;
  return status === "kept" ? `${removed}, mantido no sistema` : removed;
}

function Line({ label, value }: { label: string; value: string | null | undefined }) {
  return (
    <div className="flex justify-between gap-4 border-b border-foreground/30 py-1">
      <dt>{label}</dt>
      <dd className="text-right font-medium tabular-nums wrap-anywhere">{value || "—"}</dd>
    </div>
  );
}

export function TicketPrint({ ticket }: { ticket: Ticket }) {
  const printing = usePrinting();
  const companyName = useActiveCompany()?.company.name;
  if (!printing) return null;
  const marks = [
    isManualTicket(ticket) ? "Ticket lançado manualmente" : null,
    ticket.corrected ? "Ticket corrigido" : null,
    removedMark(ticket.scale_removal?.status),
  ].filter((mark) => mark !== null);
  const person = (role: (typeof PRINTED_ROLES)[number]) => {
    const participant = participantOf(ticket, role);
    if (!participant) return null;
    if (role === "driver" && !isManualTicket(ticket)) return participant.name ?? participant.external_id;
    return participant.own_stock ? OWN_STOCK_LABEL : (participant.partner_name ?? participant.name);
  };
  const carrier = participantOf(ticket, "carrier");
  return (
    <section data-ticket-print="" className="hidden bg-background text-sm text-foreground print:block">
      <style ref={onlyWhileShown}>{"@page { size: A4 portrait; margin: 12mm; }"}</style>
      <p>{companyName}</p>
      <h1 className="text-xl font-semibold">{`Ticket ${ticket.scale_code}`}</h1>
      {marks.map((mark) => (
        <p key={mark} className="mt-1 border border-foreground px-2 py-1 font-semibold">
          {mark}
        </p>
      ))}
      <dl className="mt-3">
        <Line label="Sentido" value={DIRECTION_LABELS[ticket.direction]} />
        <Line label="1ª pesagem" value={ticket.first_weighing_at ? formatDateTime(ticket.first_weighing_at) : null} />
        <Line label="2ª pesagem" value={ticket.second_weighing_at ? formatDateTime(ticket.second_weighing_at) : null} />
        <Line label="Placa" value={[ticket.tractor_plate, ...ticket.trailer_plates].filter(Boolean).join(", ")} />
        {PRINTED_ROLES.map((role) => (
          <Line key={role} label={PARTNER_TYPE_LABELS[role]} value={person(role)} />
        ))}
        {carrier ? (
          <Line label={PARTNER_TYPE_LABELS.carrier} value={carrier.partner_name ?? carrier.name ?? carrier.external_id} />
        ) : null}
        <Line label="Produto" value={ticket.product ? (ticket.product.product_name ?? ticket.product.name) : null} />
      </dl>
      <dl className="mt-4">
        <Line label="Peso bruto" value={weight(ticket.gross_weight_kg)} />
        <Line label="Tara" value={weight(ticket.tare_weight_kg)} />
        <Line label="Peso líquido" value={weight(ticket.net_weight_kg)} />
        {ticket.discounts.map((discount) => (
          <Line key={discount.alias_id} label={`Desconto: ${discount.name ?? discount.external_id}`} value={taken(kgDecimalToGrams(discount.weight_kg))} />
        ))}
        <Line label="Descontos" value={taken(discountsTotal(ticket))} />
        <Line label="Peso final" value={weight(ticket.final_weight_kg)} />
        {isGrainTicket(ticket) ? <Line label="Peso final em sacas" value={weight(ticket.final_weight_kg, "sc")} /> : null}
      </dl>
      {sentBeforeRule(ticket) ? <p className="mt-2">{SENT_BEFORE_RULE}</p> : null}
    </section>
  );
}
