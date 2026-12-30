import { noticeSource, type AppNotice, type NoticeSource } from "@/components/shared/notice-source";
import { formatYearMonth } from "@/lib/month";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import type { Membership } from "@/lib/permissions";
import { useChangedMonthsQuery } from "@/lib/records/changed-months";

const ID = "period-changed";

type Changed = { month: string; invoice_id: string; invoice_number: number | null };

function toNotice({ month, invoice_id, invoice_number }: Changed): AppNotice {
  const note = invoice_number === null ? "Uma nota" : `A nota ${invoice_number}`;
  return {
    id: `${ID}-${month}-${invoice_id}`,
    category: "closing",
    title: "Nota cancelada depois do fechamento",
    detail: `${note} de ${formatYearMonth(month)} foi cancelada na SEFAZ depois do fechamento do mês.`,
    href: `/financeiro/fechamento/${month}`,
  };
}

export function useChangedMonthNotices(membership: Membership): NoticeSource {
  const allowed = membership.role === "owner";
  const changed = useChangedMonthsQuery(allowed, useNoticeSoundOn());
  return noticeSource(
    changed,
    allowed,
    ({ data }) => data.map(toNotice),
    ({ data }, readAt) => [
      {
        id: ID,
        count: data.length,
        tone: "notice",
        readAt,
        toastFor: data.length > 0 ? toNotice(data[0]).id : undefined,
      },
    ],
  );
}
