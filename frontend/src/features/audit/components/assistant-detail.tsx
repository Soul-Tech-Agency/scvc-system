"use client";

import { TextLink } from "@/components/shared/text-link";
import { LabeledValue } from "@/components/shared/labeled-value";

import { useAssistantConnections } from "../api/assistants";
import { CHANGE_RECORDS_PATH, REQUEST_RECORDS_PATH } from "../lib/audit-params";

export const SEE_CONNECTION_LINK = "Ver tudo desta conexão";
export const ENDED_OR_OTHER = "via assistente · conexão encerrada ou de outro membro";

export function AssistantDetail({
  connectionId,
  listPath,
}: {
  connectionId: string | null;
  listPath: typeof CHANGE_RECORDS_PATH | typeof REQUEST_RECORDS_PATH;
}) {
  const { connections, memberNames, isLoading, isError } = useAssistantConnections({ enabled: connectionId !== null });
  if (connectionId === null) return null;
  const connection = connections.find((item) => item.id === connectionId);
  const member = connection ? memberNames.get(connection.user_id) : undefined;
  const text = isLoading || isError
    ? "via assistente"
    : connection
      ? `via assistente · ${connection.client_name}${member ? ` de ${member}` : ""}`
      : ENDED_OR_OTHER;
  return (
    <LabeledValue
      label="Assistente"
      value={
        <span className="flex flex-col gap-1">
          <span>{text}</span>
          <TextLink href={`${listPath}?assistente=${connectionId}`} className="self-start">
            {SEE_CONNECTION_LINK}
          </TextLink>
        </span>
      }
    />
  );
}
