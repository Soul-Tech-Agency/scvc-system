"use client";

import { useState } from "react";

import { OptionCombobox } from "@/components/shared/option-combobox";
import { type AssistantConnection } from "@/lib/assistant-connections";
import { formatDate } from "@/lib/formatters";

import { useAssistantConnections } from "../api/assistants";
import { FILTER_WIDTH, NOTHING_FOUND, optionCountText } from "../lib/audit-labels";

export const ASSISTANT_FILTER_LABEL = "Assistente";
export const ENDED_CONNECTION = "Conexão encerrada";

export function connectionLabel(
  connection: AssistantConnection,
  memberNames: ReadonlyMap<string, string>,
): string {
  const member = memberNames.get(connection.user_id);
  return member ? `${member} · ${connection.client_name}` : connection.client_name;
}

export function AssistantFilter({
  value,
  onChange,
}: {
  value: string | null;
  onChange: (value: string | null) => void;
}) {
  const [opened, setOpened] = useState(false);
  const { connections, memberNames, isLoading, isError, refetch } = useAssistantConnections({
    enabled: opened || value !== null,
  });
  const options = connections.map((connection) => ({
    value: connection.id,
    label: connectionLabel(connection, memberNames),
    description: `conectado em ${formatDate(connection.created_at)}`,
  }));
  const selected = options.find((option) => option.value === value)?.label ?? null;

  return (
    <OptionCombobox
      variant="filter"
      label={ASSISTANT_FILTER_LABEL}
      allLabel="Todos"
      value={value}
      onChange={onChange}
      options={options}
      selectedLabel={selected ?? (isLoading ? null : ENDED_CONNECTION)}
      selectedLoading={isLoading}
      isLoading={opened && isLoading}
      isError={isError}
      onRetry={refetch}
      onOpenChange={(open) => {
        if (open) setOpened(true);
      }}
      searchLabel="Buscar assistente"
      emptyText={NOTHING_FOUND}
      countText={optionCountText}
      className={FILTER_WIDTH}
    />
  );
}
