import { noticeSource, type AppNotice, type NoticeSource } from "@/components/shared/notice-source";
import type { components } from "@/lib/api/schema";
import { formatDate } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";
import type { CompanyKind } from "@/lib/navigation";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { formatPercent } from "@/lib/percent";
import { hasPermission, type Membership } from "@/lib/permissions";
import { useWithholdingNoticesQuery } from "@/lib/records/withholding-notices";
import { PAYABLES_PATH, WITHHOLDING_TAXES_PATH, producerWithholdingsHref, purchaseHref } from "@/lib/routes";

const ID = "withholding";

type Withholding = components["schemas"]["WithholdingNoticeData"];

function toNotice(notice: Withholding, can: (permission: string) => boolean): AppNotice {
  const { id, kind, purchase_id, tax_name, reason, changed_by_name, occurred_at } = notice;
  const who = `${changed_by_name ? `, por ${changed_by_name}` : ""} em ${formatDate(occurred_at)}`;
  const base = { id: `${ID}-${id}`, category: "purchases" } as const;
  const href = can("purchase:read") && purchase_id ? purchaseHref(purchase_id) : PAYABLES_PATH;
  const taxesHref = can("withholding_tax:read") ? WITHHOLDING_TAXES_PATH : PAYABLES_PATH;
  if (kind === "rate_changed") {
    return {
      ...base,
      title: "Percentual de imposto mudou",
      detail: `${tax_name}: de ${formatPercent(notice.previous_rate)} para ${formatPercent(notice.rate)}${who}. Motivo: ${reason}`,
      href: taxesHref,
    };
  }
  if (kind === "tax_removed") {
    return {
      ...base,
      title: "Imposto tirado de uma compra",
      detail: `${tax_name}${who}. Motivo: ${reason}`,
      href,
    };
  }
  if (kind === "tax_stopped") {
    return {
      ...base,
      title: "Imposto deixou de ser retido",
      detail: `${tax_name}${who}. Motivo: ${reason}`,
      href: taxesHref,
    };
  }
  if (kind === "producer_stopped") {
    return {
      ...base,
      title: "Produtor ficou sem o imposto",
      detail: `${tax_name}, de ${notice.producer_name ?? "um produtor"}${who}. Motivo: ${reason}`,
      href:
        notice.producer_id === null
          ? taxesHref
          : can("withholding_tax:read") && can("partner:read")
            ? producerWithholdingsHref(notice.producer_id)
            : PAYABLES_PATH,
    };
  }
  return {
    ...base,
    title: "Retenção mudou de mês",
    detail: `${tax_name}: de ${formatYearMonth(notice.previous_month ?? "")} para ${formatYearMonth(notice.month ?? "")}, pela nota da compra, em ${formatDate(occurred_at)}.`,
    href,
  };
}

export function useWithholdingNotices(kind: CompanyKind, membership: Membership): NoticeSource {
  const allowed = kind === "grain_merchant" && hasPermission(membership, "title:read");
  const isSoundOn = useNoticeSoundOn();
  const notices = useWithholdingNoticesQuery(allowed, isSoundOn);
  return noticeSource(
    notices,
    allowed,
    ({ data }) => data.map((notice) => toNotice(notice, (permission) => hasPermission(membership, permission))),
    ({ data }, readAt) => [
      {
        id: ID,
        count: data.length,
        tone: "notice",
        readAt,
        toastFor: data.length > 0 ? `${ID}-${data[0].id}` : undefined,
      },
    ],
  );
}
