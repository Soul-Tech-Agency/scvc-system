import { noticeSource, type AppNotice, type NoticeSource } from "@/components/shared/notice-source";
import type { components } from "@/lib/api/schema";
import { formatCount, formatDate } from "@/lib/formatters";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { paymentMethodLabel } from "@/lib/payment-accounts";
import { addDays, todayInBrasilia } from "@/lib/period";
import type { Membership } from "@/lib/permissions";
import { usePaymentAccountChangesQuery } from "@/lib/records/payment-account-changes";

const ID = "payment-account-changed";
const TITLE = "Conta de pagamento alterada";
const SHOWN_DAYS = 30;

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
    isSoon: true,
    title: `${TITLE}: ${change.partner_name ?? "parceiro removido"}`,
    detail: `${paymentMethodLabel(change.method)}, ${what} por ${authorOf(change)} em ${formatDate(change.changed_at)}. Confira antes de pagar.`,
    href: change.partner_removed ? "/parceiros" : `/parceiros/${change.partner_id}/contas-para-pagamento`,
  };
}

function allNotice(total: number, shown: number): AppNotice {
  const today = todayInBrasilia();
  const period = `periodo=personalizado&de=${addDays(today, -SHOWN_DAYS)}&ate=${today}`;
  return {
    id: `${ID}-all`,
    category: "finance",
    isSoon: true,
    title: `${formatCount(total)} mudanças em contas de pagamento`,
    detail: `Aqui aparecem só as ${formatCount(shown)} mais novas. Veja todas no registro de alterações.`,
    href: `/auditoria/alteracoes?entidade=partner_payment_account&${period}`,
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
      ...(total > data.length ? [allNotice(total, data.length)] : []),
      ...data.map(toNotice),
    ],
    ({ data: [newest] }, readAt) => [
      {
        id: ID,
        count: newest ? Date.parse(newest.changed_at) : 0,
        tone: "notice",
        readAt,
        toastFor: newest ? toNotice(newest).id : undefined,
      },
    ],
  );
}
