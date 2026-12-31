import { noticeSource, type NoticeSource } from "@/components/shared/notice-source";
import { ALL_HARVESTS_PARAM } from "@/lib/default-harvest";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { hasPermission, type Membership } from "@/lib/permissions";
import { WAITING_LOADS_PERMISSIONS, useWaitingLoadsQuery } from "@/lib/records/waiting-loads";

const ID = "contract-waiting-loads";

export function useWaitingLoadNotices(membership: Membership): NoticeSource {
  const allowed = WAITING_LOADS_PERMISSIONS.every((permission) => hasPermission(membership, permission));
  const isSoundOn = useNoticeSoundOn();
  return noticeSource(
    useWaitingLoadsQuery(allowed, isSoundOn),
    allowed,
    ({ meta: { total } }) =>
      total > 0
        ? [
            {
              id: ID,
              category: "contracts",
              title: "Cargas para escolher o contrato",
              detail: "O cliente tem contrato aberto. Escolha para qual a carga vai.",
              count: total,
              href: `/comercial/vendas?escolher_contrato=1&periodo=todos&safra=${ALL_HARVESTS_PARAM}`,
            },
          ]
        : [],
    ({ meta: { total } }, readAt) => [{ id: ID, count: total, tone: "notice", readAt, toastFor: ID }],
  );
}
