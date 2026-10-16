"use client";

import { useState } from "react";

import { OptionCombobox } from "@/components/shared/option-combobox";

import { useActorLists } from "../api/actors";
import { FILTER_WIDTH, NOTHING_FOUND, optionCountText, type LabelOption } from "../lib/audit-labels";
import { YOU_TEXT, type ActorFields } from "./actor-name";

export const ACTOR_FILTER_LABEL = "Quem fez";
export const PERSON_HINT = "Pessoa";
export const KEY_HINT = "Chave de integração";
export const UNKNOWN_ACTOR = "Pessoa não encontrada";

export function ActorFilter({
  value,
  onChange,
  meId,
  rows = [],
}: {
  value: string | null;
  onChange: (value: string | null) => void;
  meId: string | null;
  rows?: readonly ActorFields[];
}) {
  const [opened, setOpened] = useState(false);
  const lists = useActorLists({ enabled: opened || (value !== null && value !== meId) });
  const options: LabelOption[] = [
    ...(meId ? [{ value: meId, label: YOU_TEXT, description: PERSON_HINT }] : []),
    ...lists.members
      .filter((member) => member.user_id !== meId)
      .map((member) => ({ value: member.user_id, label: member.name, description: PERSON_HINT })),
    ...lists.keys.map((key) => ({ value: key.id, label: key.name, description: KEY_HINT })),
  ];
  const fromRows = rows.find((row) => row.actor_id === value && row.actor_name)?.actor_name ?? null;
  const selectedLabel = fromRows ?? (lists.isLoading ? null : UNKNOWN_ACTOR);

  return (
    <OptionCombobox
      variant="filter"
      label={ACTOR_FILTER_LABEL}
      allLabel="Todos"
      value={value}
      onChange={onChange}
      options={options}
      selectedLabel={selectedLabel}
      selectedLoading={lists.isLoading}
      isLoading={opened && lists.isLoading}
      isError={lists.isError}
      onRetry={lists.refetch}
      onOpenChange={(open) => {
        if (open) setOpened(true);
      }}
      searchLabel={`Buscar ${ACTOR_FILTER_LABEL.toLocaleLowerCase("pt-BR")}`}
      emptyText={NOTHING_FOUND}
      countText={optionCountText}
      className={FILTER_WIDTH}
    />
  );
}
