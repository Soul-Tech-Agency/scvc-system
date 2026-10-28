import { useQuery } from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { assistantConnectionsQueryOptions, type AssistantConnectionView } from "@/lib/assistant-connections";

import { useActorLists } from "./actors";

export function useAssistantConnections({ enabled }: { enabled: boolean }) {
  const view: AssistantConnectionView = useActiveCompany()?.membership.role === "owner" ? "company" : "own";
  const connections = useQuery({ ...assistantConnectionsQueryOptions(view), enabled });
  const lists = useActorLists({ enabled });
  const memberNames = new Map(lists.members.map((member) => [member.user_id, member.name]));
  return {
    connections: connections.data?.data ?? [],
    memberNames,
    isLoading: enabled && (connections.isPending || lists.isLoading),
    isError: connections.isError,
    refetch: () => void connections.refetch(),
  };
}
