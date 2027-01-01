import { noticeSource, type AppNotice, type NoticeSource } from "@/components/shared/notice-source";
import { formatDate } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import type { Membership } from "@/lib/permissions";
import { useReopenedPeriodsQuery } from "@/lib/records/reopened-periods";
import { shortText } from "@/lib/short-text";

const ID = "period-reopened";

type Reopened = {
  account_name: string | null;
  months: string[];
  reopened_at: string;
  reopened_by_name: string | null;
  reason: string;
};

function toNotice({ account_name, months, reopened_at, reopened_by_name, reason }: Reopened): AppNotice {
  return {
    id: `${ID}-${reopened_at}-${account_name ?? ""}`.replace(/[^\p{L}\p{N}]+/gu, "-"),
    category: "closing",
    title: account_name === null ? "Mês reaberto" : `Conta ${account_name} reaberta`,
    detail: `${months.map(formatYearMonth).join(", ")}, por ${reopened_by_name ?? "outro dono"} em ${formatDate(reopened_at)}. Motivo: ${shortText(reason)}`,
    isLong: true,
    href: `/financeiro/fechamento/${months[0]}`,
  };
}

export function useReopenNotices(membership: Membership): NoticeSource {
  const allowed = membership.role === "owner";
  const isSoundOn = useNoticeSoundOn();
  const reopened = useReopenedPeriodsQuery(allowed, isSoundOn);
  return noticeSource(
    reopened,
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
