import { Bot } from "lucide-react";

import { Badge } from "@/components/ui/badge";

import type { ActorKind } from "../api/types";

export const YOU_TEXT = "Você";
export const SYSTEM_TEXT = "Sistema";
export const INTEGRATION_TEXT = "Chave de integração";
export const REMOVED_ACCOUNT_TEXT = "Conta removida";
export const REMOVED_ACCOUNT_TITLE = "A conta desta pessoa foi removida do sistema.";
export const ANONYMOUS_TEXT = "Sem login";
export const VIA_ASSISTANT_TEXT = "via assistente";

export type ActorFields = {
  actor_kind: ActorKind;
  actor_id: string | null;
  actor_name: string | null;
  assistant_connection_id?: string | null;
};

export function actorText(actor: ActorFields): string {
  switch (actor.actor_kind) {
    case "user":
      return actor.actor_name ?? REMOVED_ACCOUNT_TEXT;
    case "integration":
      return actor.actor_name ?? INTEGRATION_TEXT;
    case "system":
      return SYSTEM_TEXT;
    case "anonymous":
      return ANONYMOUS_TEXT;
  }
}

function ViaAssistantBadge() {
  return (
    <Badge variant="outline">
      <Bot aria-hidden="true" />
      {VIA_ASSISTANT_TEXT}
    </Badge>
  );
}

export function ActorName({ actor, meId }: { actor: ActorFields; meId: string | null }) {
  if (actor.actor_kind === "user" && actor.actor_name === null) {
    return (
      <span className="inline-flex max-w-full flex-wrap items-center gap-x-2 gap-y-1">
        <span title={REMOVED_ACCOUNT_TITLE}>{REMOVED_ACCOUNT_TEXT}</span>
        {actor.assistant_connection_id ? <ViaAssistantBadge /> : null}
      </span>
    );
  }
  const isMe = actor.actor_kind === "user" && meId !== null && actor.actor_id === meId;
  return (
    <span className="inline-flex max-w-full flex-wrap items-center gap-x-2 gap-y-1">
      <span className="min-w-0 wrap-anywhere">{actorText(actor)}</span>
      {isMe ? <Badge variant="outline">{YOU_TEXT}</Badge> : null}
      {actor.assistant_connection_id ? <ViaAssistantBadge /> : null}
    </span>
  );
}
