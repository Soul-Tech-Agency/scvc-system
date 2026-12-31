import { noticeSource, type NoticeSource } from "@/components/shared/notice-source";
import { formatCount } from "@/lib/formatters";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import type { Membership } from "@/lib/permissions";
import { canRecordRequestExpense, usePendingExpensesQuery } from "@/lib/records/pending-expenses";
import { PENDING_EXPENSES_HREF } from "@/lib/routes";

const ID = "purchases-pending-expense";

export function usePurchaseNotices(membership: Membership): NoticeSource {
  const allowed = canRecordRequestExpense(membership);
  const isSoundOn = useNoticeSoundOn();
  const pending = usePendingExpensesQuery(allowed, isSoundOn);
  return noticeSource(
    pending,
    allowed,
    ({ meta: { total } }) =>
      total > 0
        ? [
            {
              id: ID,
              category: "purchases",
              title: "Falta lançar a despesa",
              detail: total === 1 ? "1 pedido comprado" : `${formatCount(total)} pedidos comprados`,
              count: total,
              href: PENDING_EXPENSES_HREF,
            },
          ]
        : [],
    ({ data, meta: { total } }, readAt) => [
      {
        id: ID,
        count: total,
        items: data.length >= total ? data.map(({ id }) => id) : undefined,
        tone: "notice",
        readAt,
        toastFor: ID,
      },
    ],
  );
}
