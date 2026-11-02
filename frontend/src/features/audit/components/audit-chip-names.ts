import { CHIP_NAME_LOADING, CHIP_NAME_UNKNOWN } from "@/lib/chip-name";

import { useActorLists } from "../api/actors";
import { useAssistantConnections } from "../api/assistants";
import { ENDED_CONNECTION, connectionLabel } from "./assistant-filter";
import { YOU_TEXT, type ActorFields } from "./actor-name";

export function useActorChipName(
  id: string | null,
  meId: string | null,
  rows: readonly ActorFields[] = [],
): string | null {
  const isMe = id !== null && id === meId;
  const fromRows = rows.find((row) => row.actor_id === id && row.actor_name)?.actor_name ?? null;
  const lists = useActorLists({ enabled: id !== null && !isMe && fromRows === null });
  if (id === null) return null;
  if (isMe) return YOU_TEXT;
  if (fromRows) return fromRows;
  const listed =
    lists.members.find((member) => member.user_id === id)?.name ?? lists.keys.find((key) => key.id === id)?.name;
  if (listed) return listed;
  return lists.isLoading ? CHIP_NAME_LOADING : CHIP_NAME_UNKNOWN;
}

export function useAssistantChipName(id: string | null): string | null {
  const { connections, memberNames, isLoading } = useAssistantConnections({ enabled: id !== null });
  if (id === null) return null;
  const connection = connections.find((each) => each.id === id);
  if (connection) return connectionLabel(connection, memberNames);
  return isLoading ? CHIP_NAME_LOADING : ENDED_CONNECTION;
}
