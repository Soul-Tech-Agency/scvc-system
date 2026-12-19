"use client";

import { useState, type Ref } from "react";

import { AsyncCombobox, type ComboboxOption } from "@/components/shared/async-combobox";
import { formatDateTime } from "@/lib/formatters";
import { formatWeightKg } from "@/lib/units";

import { candidatesOf, redosOf, useRedoTargets } from "../api/scale-changes";
import { isHeldAtScale } from "../api/scale-removals";
import type { Ticket } from "../api/tickets";
import { ticketCountText } from "../lib/labels";
import { differenceText } from "../lib/scale-change";
import { participantOf } from "../lib/ticket-view";

export const NO_TICKET_FOUND = "Nenhum ticket encontrado nesta balança.";
export const NO_NEW_TICKET = "Sem novo ticket";
const NONE = "__sem-novo-ticket__";

function resultDescription(ticket: Ticket): string {
  const producer = participantOf(ticket, "producer");
  const name = producer?.partner_name ?? producer?.name ?? null;
  return [formatDateTime(ticket.second_weighing_at), name, formatWeightKg(ticket.final_weight_kg)]
    .filter((part): part is string => Boolean(part))
    .join(" · ");
}

export function presetLabels(ticket: Ticket): Record<string, string> {
  const labels: Record<string, string> = {};
  for (const redo of redosOf(ticket)) {
    if (redo.role === "old") labels[redo.other_ticket_id] = redo.other_scale_code;
  }
  for (const candidate of candidatesOf(ticket)) labels[candidate.ticket_id] = candidate.scale_code;
  return labels;
}

export function TicketCombobox({
  id,
  ticket,
  value,
  onChange,
  ref,
  onBlur,
  ...aria
}: {
  id?: string;
  ticket: Ticket;
  value: string | null;
  onChange: (value: string | null) => void;
  ref?: Ref<HTMLButtonElement>;
  onBlur?: () => void;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
}) {
  const [search, setSearch] = useState("");
  const [opened, setOpened] = useState(false);
  const [labels, setLabels] = useState<Record<string, string>>(() => presetLabels(ticket));
  const results = useRedoTargets(ticket.scale_id, search, opened);

  const suggested = redosOf(ticket).filter((redo) => redo.role === "old" && redo.status === "suggested");
  const leading: ComboboxOption[] = [
    { value: NONE, label: NO_NEW_TICKET },
    ...suggested.map((redo) => ({
      value: redo.other_ticket_id,
      label: redo.other_scale_code,
      description: `Sugerido · ${differenceText(redo.difference_kg)}`,
    })),
    ...candidatesOf(ticket)
      .filter((candidate) => !suggested.some((redo) => redo.other_ticket_id === candidate.ticket_id))
      .map((candidate) => ({
        value: candidate.ticket_id,
        label: candidate.scale_code,
        description: `Possível · ${differenceText(candidate.difference_kg)}`,
      })),
  ];
  const offered = new Set(leading.map((option) => option.value));
  const found = (results.data?.data ?? []).filter(
    (row) => row.id !== ticket.id && row.scale_id === ticket.scale_id && !isHeldAtScale(row) && !offered.has(row.id),
  );
  const options: ComboboxOption[] = found.map((row) => ({
    value: row.id,
    label: row.scale_code,
    description: resultDescription(row),
  }));

  return (
    <AsyncCombobox
      id={id}
      ref={ref}
      value={value}
      selectedLabel={value ? (labels[value] ?? null) : null}
      onChange={(option) => {
        if (option === null || option.value === NONE) {
          onChange(null);
          return;
        }
        setLabels((current) => ({ ...current, [option.value]: option.label }));
        onChange(option.value);
      }}
      leadingOptions={leading}
      options={options}
      onSearchChange={setSearch}
      onOpenChange={(open) => {
        if (open) setOpened(true);
      }}
      isLoading={results.isFetching && search.trim().length > 0 && !results.data}
      isError={results.isError}
      onRetry={() => void results.refetch()}
      hasMore={(results.data?.meta.total ?? 0) > (results.data?.data.length ?? 0)}
      placeholder="Escolha o novo ticket"
      searchLabel="Buscar ticket pelo código"
      sheetTitle="Novo ticket"
      emptyText={NO_TICKET_FOUND}
      countText={ticketCountText}
      onBlur={onBlur}
      {...aria}
    />
  );
}
