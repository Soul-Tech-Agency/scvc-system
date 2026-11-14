import { useQuery } from "@tanstack/react-query";

import { fetchMemberNames, memberNameKeys } from "@/lib/records/member-names";

const PARAMS = { per_page: 100 };

export function useMemberNameMap() {
  const names = useQuery({
    queryKey: memberNameKeys.list(PARAMS),
    queryFn: ({ signal }) => fetchMemberNames(PARAMS, { signal }),
    staleTime: 5 * 60_000,
  });
  const map = new Map((names.data?.data ?? []).map((member) => [member.user_id, member.name]));
  return (userId: string): string | null => map.get(userId) ?? null;
}
