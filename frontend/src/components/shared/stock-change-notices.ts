import { noticeSource, type AppNotice, type NoticeSource } from "@/components/shared/notice-source";
import type { components } from "@/lib/api/schema";
import { formatDate } from "@/lib/formatters";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import type { Membership } from "@/lib/permissions";
import { useStockChangesQuery } from "@/lib/records/stock-changes";

const ID = "stock-change";

type StockChange = components["schemas"]["StockChangeData"];

function nameOf({ kind, without_charge }: StockChange): string {
  if (kind === "loss") return "Perda";
  if (kind === "adjustment") return "Ajuste";
  return without_charge ? "Transferência sem cobrança" : "Correção";
}

function toNotice(change: StockChange): AppNotice {
  const reason = change.reason ? `. Motivo: ${change.reason}` : "";
  return {
    id: `${ID}-${change.movement_id}`,
    category: "stock",
    title: `${nameOf(change)} no estoque de ${change.product_name ?? "um produto"}`,
    detail: `Por ${change.registered_by_name ?? "uma integração"} em ${formatDate(change.registered_at)}${reason}`,
    href: `/estoque/movimentos/${change.movement_id}`,
  };
}

export function useStockChangeNotices(membership: Membership): NoticeSource {
  const allowed = membership.role === "owner";
  const isSoundOn = useNoticeSoundOn();
  const changes = useStockChangesQuery(allowed, isSoundOn);
  return noticeSource(
    changes,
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
