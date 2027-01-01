import { noticeSource, type AppNotice, type NoticeSource } from "@/components/shared/notice-source";
import type { components } from "@/lib/api/schema";
import { formatCount, formatDate } from "@/lib/formatters";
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

function authorOf({ registered_by_name, by_integration }: StockChange): string {
  return registered_by_name ?? (by_integration ? "uma integração" : "usuário removido");
}

function toNotice(change: StockChange): AppNotice {
  const text = change.reason ?? "";
  const reason = text ? `. Motivo: ${text.length > 200 ? `${text.slice(0, 200)}…` : text}` : "";
  return {
    id: `${ID}-${change.movement_id}`,
    category: "stock",
    title: `${nameOf(change)} no estoque de ${change.product_name ?? "um produto"}`,
    detail: `Por ${authorOf(change)} em ${formatDate(change.registered_at)}${reason}`,
    isLong: Boolean(change.reason),
    href: `/estoque/movimentos/${change.movement_id}`,
  };
}

function restNotice(rest: number): AppNotice {
  return {
    id: `${ID}-rest`,
    category: "stock",
    title: `E mais ${formatCount(rest)}`,
    detail: rest === 1 ? "Outra alteração no estoque. Veja nos movimentos" : "Outras alterações no estoque. Veja nos movimentos",
    href: "/estoque/movimentos",
  };
}

export function useStockChangeNotices(membership: Membership): NoticeSource {
  const allowed = membership.role === "owner";
  const isSoundOn = useNoticeSoundOn();
  const changes = useStockChangesQuery(allowed, isSoundOn);
  return noticeSource(
    changes,
    allowed,
    ({ data, total }) => [
      ...data.map(toNotice),
      ...(total > data.length ? [restNotice(total - data.length)] : []),
    ],
    ({ data, total }, readAt) => [
      {
        id: ID,
        count: total,
        tone: "notice",
        readAt,
        toastFor: data.length > 0 ? toNotice(data[0]).id : undefined,
      },
    ],
  );
}
