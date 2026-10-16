"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useId, useRef, useState, type KeyboardEvent } from "react";

import { FieldErrorMessage, FieldLabelText } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage } from "@/lib/api/api-error";
import { formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { formatQuantity } from "@/lib/units";

import { ticketsByCodeQueryOptions, type Ticket } from "../api/stock";

export const TICKET_FIELD_TEXTS = {
  legend: "Ticket",
  code: "Código do ticket",
  search: "Buscar",
  change: "Trocar",
  none: "Nenhum ticket com este código.",
  choose: "Escolha o ticket",
  noPermission: "Você não tem permissão para ver os tickets.",
};

export function directionWord(direction: string): string {
  return direction === "inbound" ? "Entrada" : "Saída";
}

export function ticketProductName(ticket: Pick<Ticket, "product">): string | null {
  const product = ticket.product;
  if (!product) return null;
  return product.product_name ?? product.name ?? (product.external_id ? `Código ${product.external_id}` : null);
}

export function ticketSummary(ticket: Ticket): string {
  return [
    `Ticket ${ticket.scale_code}`,
    directionWord(ticket.direction),
    ticketProductName(ticket),
    `${formatQuantity(ticket.net_weight_kg, "kg", { base: "kg" })} líquidos`,
    formatDate(ticket.second_weighing_at),
  ]
    .filter(Boolean)
    .join(" · ");
}

export function ticketOption(ticket: Ticket): string {
  return [`Ticket ${ticket.scale_code}`, ticket.scale_name, formatDate(ticket.second_weighing_at)]
    .filter(Boolean)
    .join(" · ");
}

export function TicketSummary({ ticket, onChange }: { ticket: Ticket | null; onChange?: () => void }) {
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
      {ticket ? <p className="text-sm tabular-nums wrap-anywhere">{ticketSummary(ticket)}</p> : null}
      {onChange ? (
        <Button type="button" variant="link" className="h-auto px-0 max-md:min-h-11" onClick={onChange}>
          {TICKET_FIELD_TEXTS.change}
        </Button>
      ) : null}
    </div>
  );
}

export function TicketField({
  ticket,
  loading,
  onChoose,
  inputRef,
}: {
  ticket: Ticket | null;
  loading: boolean;
  onChoose: (ticket: Ticket | null) => void;
  inputRef?: (element: HTMLInputElement | null) => void;
}) {
  const queryClient = useQueryClient();
  const codeId = useId();
  const chooseId = useId();
  const errorId = `${codeId}-error`;
  const codeInput = useRef<HTMLInputElement | null>(null);
  const [code, setCode] = useState("");
  const [searching, setSearching] = useState(false);
  const [notFound, setNotFound] = useState(false);
  const [matches, setMatches] = useState<Ticket[]>([]);
  const [status, setStatus] = useState("");

  const search = async () => {
    const wanted = code.trim();
    if (wanted === "" || searching) return;
    setSearching(true);
    setNotFound(false);
    setMatches([]);
    try {
      const found = await queryClient.fetchQuery(ticketsByCodeQueryOptions(wanted));
      if (found.length === 0) {
        setNotFound(true);
        setStatus(TICKET_FIELD_TEXTS.none);
      } else if (found.length === 1 && found[0]) {
        setStatus(`Ticket ${found[0].scale_code} encontrado.`);
        onChoose(found[0]);
      } else {
        setMatches(found);
      }
    } catch (error) {
      notify.error(errorMessage(error));
    } finally {
      setSearching(false);
    }
  };

  const searchOnEnter = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== "Enter") return;
    event.preventDefault();
    void search();
  };

  const change = () => {
    onChoose(null);
    setMatches([]);
    window.setTimeout(() => codeInput.current?.focus(), 0);
  };

  return (
    <FieldSet className="min-w-0 gap-2">
      <FieldLegend variant="label" className="mb-1">
        <FieldLabelText label={TICKET_FIELD_TEXTS.legend} optional />
      </FieldLegend>
      <p role="status" className="sr-only">
        {status}
      </p>
      {loading ? (
        <Skeleton className="h-5 w-72 max-w-full" />
      ) : ticket ? (
        <TicketSummary ticket={ticket} onChange={change} />
      ) : (
        <>
          <Field data-invalid={notFound ? true : undefined}>
            <FieldLabel htmlFor={codeId}>{TICKET_FIELD_TEXTS.code}</FieldLabel>
            <div className="flex gap-2">
              <Input
                id={codeId}
                ref={(element) => {
                  codeInput.current = element;
                  inputRef?.(element);
                }}
                value={code}
                inputMode="numeric"
                autoComplete="off"
                aria-invalid={notFound || undefined}
                aria-describedby={notFound ? errorId : undefined}
                onChange={(event) => {
                  setCode(event.target.value);
                  setNotFound(false);
                }}
                onKeyDown={searchOnEnter}
                className="max-w-48 max-md:h-11"
              />
              <Button
                type="button"
                variant="outline"
                disabled={searching}
                onClick={() => void search()}
                className="max-md:h-11"
              >
                {TICKET_FIELD_TEXTS.search}
              </Button>
            </div>
            {notFound ? <FieldErrorMessage id={errorId} message={TICKET_FIELD_TEXTS.none} /> : null}
          </Field>
          {matches.length > 1 ? (
            <Field>
              <FieldLabel htmlFor={chooseId}>{TICKET_FIELD_TEXTS.choose}</FieldLabel>
              <Select
                onValueChange={(next) => {
                  const chosen = matches.find((match) => match.id === next);
                  if (chosen) onChoose(chosen);
                }}
              >
                <SelectTrigger id={chooseId} className="w-full max-md:h-11">
                  <SelectValue placeholder={TICKET_FIELD_TEXTS.choose} />
                </SelectTrigger>
                <SelectContent position="popper" align="start">
                  {matches.map((match) => (
                    <SelectItem key={match.id} value={match.id}>
                      {ticketOption(match)}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </Field>
          ) : null}
        </>
      )}
    </FieldSet>
  );
}
