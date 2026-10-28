import { useQuery } from "@tanstack/react-query";

import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { assistantConnectionsQueryOptions, type AssistantConnectionView } from "@/lib/assistant-connections";

import { fetchMembers } from "./actors";
import { auditActorKeys } from "./keys";

export function useAssistantConnections({ enabled }: { enabled: boolean }) {
  const view: AssistantConnectionView = useActiveCompany()?.membership.role === "owner" ? "company" : "own";
  const canReadMembers = useCan("member:read");
  const connections = useQuery({ ...assistantConnectionsQueryOptions(view), enabled });
  const members = useQuery({
    queryKey: auditActorKeys.members(),
    queryFn: ({ signal }) => fetchMembers(signal),
    enabled: enabled && canReadMembers,
  });
  const memberNames = new Map((members.data ?? []).map((member) => [member.user_id, member.name]));
  return {
    connections: connections.data?.data ?? [],
    memberNames,
    isLoading: enabled && (connections.isPending || (canReadMembers && members.isPending)),
    isError: connections.isError,
    refetch: () => void connections.refetch(),
  };
}
