import { noticeSource, type NoticeSource } from "@/components/shared/notice-source";
import { formatCount } from "@/lib/formatters";
import type { CompanyKind } from "@/lib/navigation";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { hasPermission, type Membership } from "@/lib/permissions";
import { useRecentFarmExitCount } from "@/lib/records/farm-exits";

const ID = "farm-grain-exits";

export function useFarmExitNotices(kind: CompanyKind, membership: Membership): NoticeSource {
  const allowed = kind === "farm" && hasPermission(membership, "movement:read");
  const isSoundOn = useNoticeSoundOn();
  const exits = useRecentFarmExitCount(allowed, isSoundOn);
  return noticeSource(
    exits,
    allowed,
    (count) =>
      count === 0
        ? []
        : [
            {
              id: ID,
              category: "farm",
              title: "Saídas de grão na cerealista",
              detail: `${count === 1 ? "1 carga" : `${formatCount(count)} cargas`} da fazenda nos últimos 7 dias.`,
              count,
              href: "/estoque/saidas-na-cerealista",
            },
          ],
    (count, readAt) => [{ id: ID, count, tone: "notice", readAt, toastFor: ID }],
  );
}
