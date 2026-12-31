import { noticeSource, type NoticeSource } from "@/components/shared/notice-source";
import { formatCount } from "@/lib/formatters";
import type { CompanyKind } from "@/lib/navigation";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { hasPermission, type Membership } from "@/lib/permissions";
import { useFarmExitCounts } from "@/lib/records/farm-exits";

const ID = "farm-grain-exits";

export function useFarmExitNotices(kind: CompanyKind, membership: Membership): NoticeSource {
  const allowed = kind === "farm" && hasPermission(membership, "movement:read");
  const isSoundOn = useNoticeSoundOn();
  const exits = useFarmExitCounts(allowed, isSoundOn);
  return noticeSource(
    exits,
    allowed,
    ({ recent }) =>
      recent === 0
        ? []
        : [
            {
              id: ID,
              category: "farm",
              title: "Saídas de grão na cerealista",
              detail: `${recent === 1 ? "1 carga" : `${formatCount(recent)} cargas`} da fazenda nos últimos 7 dias.`,
              count: recent,
              href: "/estoque/saidas-na-cerealista",
            },
          ],
    ({ standing }, readAt) =>
      standing.map(([name, count]) => ({ id: `${ID}:${name}`, count, tone: "notice", readAt, toastFor: ID })),
  );
}
