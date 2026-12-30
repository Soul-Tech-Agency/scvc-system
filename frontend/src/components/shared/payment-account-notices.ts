import { useState } from "react";

import { noticeSource, type AppNotice, type NoticeSignal, type NoticeSource } from "@/components/shared/notice-source";
import type { components } from "@/lib/api/schema";
import { formatCount, formatDateTimeText } from "@/lib/formatters";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { paymentMethodLabel } from "@/lib/payment-accounts";
import { addDays, todayInBrasilia } from "@/lib/period";
import type { Membership } from "@/lib/permissions";
import { usePaymentAccountChangesQuery } from "@/lib/records/payment-account-changes";

const ID = "payment-account-changed";
const TITLE = "Conta de pagamento alterada";
const SHOWN_DAYS = 30;
const TOTALS_PER_INSTANT = 1000;

type Change = components["schemas"]["PaymentAccountChangeData"];
type Changes = components["schemas"]["PaymentAccountChangeListBody"];
type Mark = { newestAt: number; total: number };

const NOTHING: Changes = { data: [], total: 0 };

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
    detail: `${paymentMethodLabel(change.method)}, ${what} por ${authorOf(change)} em ${formatDateTimeText(change.changed_at)}. Confira antes de pagar.`,
    href: change.partner_removed ? "/parceiros" : `/parceiros/${change.partner_id}/contas-para-pagamento`,
  };
}

function manyTitle(count: number): string {
  return `${formatCount(count)} mudanças em contas de pagamento`;
}

function allNotice(total: number, shown: number): AppNotice {
  const today = todayInBrasilia();
  const period = `periodo=personalizado&de=${addDays(today, -SHOWN_DAYS)}&ate=${today}`;
  return {
    id: `${ID}-all`,
    category: "finance",
    isSoon: true,
    title: manyTitle(total),
    detail: `Aqui aparecem só as ${formatCount(shown)} mais novas. Veja todas no registro de alterações.`,
    href: `/auditoria/alteracoes?entidade=partner_payment_account&${period}`,
  };
}

function markOf({ data, total }: Changes): Mark {
  return { newestAt: data.length > 0 ? Date.parse(data[0].changed_at) : 0, total };
}

function toSignal(changes: Changes, before: Mark, readAt: number): NoticeSignal {
  const { data, total } = changes;
  const { newestAt } = markOf(changes);
  const newer = data.filter(({ changed_at }) => Date.parse(changed_at) > before.newestAt).length;
  const arrived = Math.max(newer, total - before.total);
  const all = total > data.length ? allNotice(total, data.length) : null;
  const newest = data.length > 0 ? toNotice(data[0]) : null;
  const isOneNewer = newer === 1 && arrived === 1;
  return {
    id: ID,
    count: newestAt * TOTALS_PER_INSTANT + Math.min(total, TOTALS_PER_INSTANT - 1),
    tone: "notice",
    readAt,
    toastFor: ((isOneNewer ? null : all) ?? newest)?.id,
    toastTitle: arrived > 1 ? manyTitle(arrived) : undefined,
  };
}

export function usePaymentAccountNotices(membership: Membership): NoticeSource {
  const allowed = membership.role === "owner";
  const isSoundOn = useNoticeSoundOn();
  const changes = usePaymentAccountChangesQuery(allowed, isSoundOn);
  const current = changes.data ?? NOTHING;
  const [reading, setReading] = useState({ current, before: markOf(current) });
  if (current !== reading.current) setReading({ current, before: markOf(reading.current) });
  return noticeSource(
    changes,
    allowed,
    ({ data, total }) => [
      ...(total > data.length ? [allNotice(total, data.length)] : []),
      ...data.map(toNotice),
    ],
    (data, readAt) => [toSignal(data, reading.before, readAt)],
  );
}
