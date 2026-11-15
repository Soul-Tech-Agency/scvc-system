import { useQuery } from "@tanstack/react-query";

import { fetchMemberNames, memberNameKeys, type MemberName } from "@/lib/records/member-names";

const PAGE_SIZE = 100;

async function fetchAllMemberNames(signal?: AbortSignal): Promise<MemberName[]> {
  const all: MemberName[] = [];
  for (let page = 1; ; page += 1) {
    const result = await fetchMemberNames({ page, per_page: PAGE_SIZE }, { signal });
    all.push(...result.data);
    if (result.data.length < PAGE_SIZE || all.length >= result.meta.total) return all;
  }
}

export function useMemberNameMap() {
  const names = useQuery({
    queryKey: [...memberNameKeys.lists(), "all"] as const,
    queryFn: ({ signal }) => fetchAllMemberNames(signal),
    staleTime: 5 * 60_000,
  });
  const map = new Map((names.data ?? []).map((member) => [member.user_id, member.name]));
  return (userId: string): string | null | undefined => {
    if (names.isPending) return undefined;
    return map.get(userId) ?? null;
  };
}
