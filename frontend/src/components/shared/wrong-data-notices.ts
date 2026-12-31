import { noticeSource, type AppNotice, type NoticeSource } from "@/components/shared/notice-source";
import { useActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { formatCount, formatDate } from "@/lib/formatters";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import type { Membership } from "@/lib/permissions";
import { useWrongDataReversalsQuery } from "@/lib/records/wrong-data-reversals";

const ID = "wrong-data";
const MAX_CARDS = 20;

type ChangeRecord = components["schemas"]["ChangeRecordData"];

function toNotice(record: ChangeRecord): AppNotice {
  const reason = (record.after as { reversal_reason?: unknown } | null)?.reversal_reason;
  const told = typeof reason === "string" && reason !== "" ? `. Motivo: ${reason}` : "";
  return {
    id: `${ID}-${record.id}`,
    category: "finance",
    title: "Pagamento estornado: lançado com dado errado",
    detail: `Por ${record.actor_name ?? "usuário removido"} em ${formatDate(record.occurred_at)}${told}`,
    isLong: true,
    href: `/auditoria/alteracoes/${record.id}`,
  };
}

function restNotice(rest: number): AppNotice {
  return {
    id: `${ID}-rest`,
    category: "finance",
    title: `E mais ${formatCount(rest)}`,
    detail: `${rest === 1 ? "Outro pagamento estornado" : "Outros pagamentos estornados"} por dado errado. Veja no registro de alterações`,
    href: "/auditoria/alteracoes",
  };
}

export function useWrongDataNotices(membership: Membership): NoticeSource {
  const allowed = membership.role === "owner";
  const userId = useActiveCompany()?.userId;
  const reversals = useWrongDataReversalsQuery(allowed, useNoticeSoundOn());
  const byOthers = (records: ChangeRecord[]) =>
    records.filter((record) => !userId || record.actor_id !== userId);
  return noticeSource(
    reversals,
    allowed,
    (records) => {
      const others = byOthers(records);
      return [
        ...others.slice(0, MAX_CARDS).map(toNotice),
        ...(others.length > MAX_CARDS ? [restNotice(others.length - MAX_CARDS)] : []),
      ];
    },
    (records, readAt) => {
      const others = byOthers(records);
      return [
        {
          id: ID,
          count: others.length,
          items: others.map((record) => record.id),
          tone: "notice",
          readAt,
          toastFor: others.length > 0 ? toNotice(others[0]).id : undefined,
        },
      ];
    },
  );
}
