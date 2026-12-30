import { noticeSource, type AppNotice, type NoticeSource } from "@/components/shared/notice-source";
import type { components } from "@/lib/api/schema";
import { formatCount, formatDate } from "@/lib/formatters";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { paymentMethodLabel } from "@/lib/payment-accounts";
import type { Membership } from "@/lib/permissions";
import { usePaymentAccountChangesQuery } from "@/lib/records/payment-account-changes";

const ID = "payment-account-changed";
const TITLE = "Conta de pagamento alterada";

type Change = components["schemas"]["PaymentAccountChangeData"];

function authorOf({ by_you, changed_by_name, by_integration }: Change): string {
  if (by_you) return "você";
  return changed_by_name ?? (by_integration ? "uma integração" : "usuário removido");
}

function toNotice(change: Change): AppNotice {
  const what = change.added ? "nova conta" : "conta alterada";
  return {
    id: `${ID}-${change.account_id}-${change.changed_at}`.replace(/[^\p{L}\p{N}]+/gu, "-"),
    category: "finance",
    title: `${TITLE}: ${change.partner_name ?? "parceiro removido"}`,
    detail: `${paymentMethodLabel(change.method)}, ${what} por ${authorOf(change)} em ${formatDate(change.changed_at)}. Confira antes de pagar.`,
    href: change.partner_removed ? "/parceiros" : `/parceiros/${change.partner_id}/contas-para-pagamento`,
  };
}

function restNotice(rest: number): AppNotice {
  return {
    id: `${ID}-rest`,
    category: "finance",
    title: `E mais ${formatCount(rest)}`,
    detail: rest === 1 ? "Outra conta de pagamento alterada. Veja nos parceiros" : "Outras contas de pagamento alteradas. Veja nos parceiros",
    href: "/parceiros",
  };
}

export function usePaymentAccountNotices(membership: Membership): NoticeSource {
  const allowed = membership.role === "owner";
  const isSoundOn = useNoticeSoundOn();
  const changes = usePaymentAccountChangesQuery(allowed, isSoundOn);
  return noticeSource(
    changes,
    allowed,
    ({ data, total }) => [
      ...data.map(toNotice),
      ...(total > data.length ? [restNotice(total - data.length)] : []),
    ],
    ({ data, total }, readAt) => {
      const newest = data.find(({ by_you }) => !by_you);
      return [
        {
          id: ID,
          count: total - data.filter(({ by_you }) => by_you).length,
          tone: "notice",
          readAt,
          toastFor: newest ? toNotice(newest).id : undefined,
        },
      ];
    },
  );
}
