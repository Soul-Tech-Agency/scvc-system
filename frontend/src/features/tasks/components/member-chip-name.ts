import { useQuery } from "@tanstack/react-query";

import { MEMBER_ME_LABEL, UNKNOWN_MEMBER_NAME } from "@/components/shared/member-combobox";
import { PICKER_PAGE_SIZE } from "@/components/shared/record-combobox";
import { meQueryOptions } from "@/lib/account/queries";
import { CHIP_NAME_LOADING } from "@/lib/chip-name";
import { fetchMemberNames, memberNameKeys } from "@/lib/records/member-names";

export function useMemberChipName(id: string | null): string | null {
  const me = useQuery({ ...meQueryOptions(), enabled: id !== null });
  const members = useQuery({
    queryKey: memberNameKeys.list({ per_page: PICKER_PAGE_SIZE }),
    queryFn: ({ signal }) => fetchMemberNames({ per_page: PICKER_PAGE_SIZE }, { signal }),
    enabled: id !== null,
  });
  if (id === null) return null;
  if (me.data?.id === id) return MEMBER_ME_LABEL;
  const name = members.data?.data.find((member) => member.user_id === id)?.name;
  return name ?? (members.isPending ? CHIP_NAME_LOADING : UNKNOWN_MEMBER_NAME);
}
