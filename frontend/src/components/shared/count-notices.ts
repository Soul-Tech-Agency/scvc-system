import { useQuery } from "@tanstack/react-query";

import {
  noticeSource,
  type AppNotice,
  type NoticeSignal,
  type NoticeSource,
} from "@/components/shared/notice-source";
import { ALL_HARVESTS_PARAM } from "@/lib/default-harvest";
import type { CompanyKind } from "@/lib/navigation";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { hasPermission, type Membership } from "@/lib/permissions";
import { isUnauthenticated } from "@/lib/query-client";
import { possibleDuplicateCountQueryOptions } from "@/lib/records/possible-duplicates";
import { canSeeScaleReviewCounter } from "@/lib/records/scale-review-summary";
import { NEGATIVE_COUNT_PARAMS, stockBalanceListQueryOptions } from "@/lib/records/stock-balances";
import { STOCK_BALANCES_PATH, TICKETS_PATH } from "@/lib/routes";

export const COUNT_REFRESH_MS = 300_000;

function refreshing(enabled: boolean, inHiddenTab: boolean) {
  return {
    refetchInterval: (query: { state: { error: unknown } }) =>
      isUnauthenticated(query.state.error) ? (false as const) : COUNT_REFRESH_MS,
    refetchIntervalInBackground: inHiddenTab,
    refetchOnWindowFocus: true,
    retry: false,
    enabled,
  };
}

function appearing(id: string) {
  return (count: number, readAt: number): NoticeSignal[] => [
    { id, count: count > 0 ? 1 : 0, tone: "notice", readAt, toastFor: id },
  ];
}

function duplicateNotices(count: number): AppNotice[] {
  if (count === 0) return [];
  return [
    {
      id: "tickets-duplicates",
      category: "tickets",
      title: count === 1 ? "Possível ticket repetido" : "Possíveis tickets repetidos",
      detail: "Confira antes de lançar",
      count,
      href: `${TICKETS_PATH}?situacao=conferir_duplicado&periodo=todos`,
    },
  ];
}

function negativeNotices(count: number): AppNotice[] {
  if (count === 0) return [];
  return [
    {
      id: "stock-negative",
      category: "stock",
      title: count === 1 ? "Saldo negativo" : "Saldos negativos",
      detail: "Há saldo abaixo de zero",
      count,
      href: `${STOCK_BALANCES_PATH}?negativo=sim&safra=${ALL_HARVESTS_PARAM}`,
    },
  ];
}

export function useDuplicateNotices(kind: CompanyKind, membership: Membership): NoticeSource {
  const allowed = canSeeScaleReviewCounter(kind, membership);
  const isSoundOn = useNoticeSoundOn();
  const count = useQuery({ ...possibleDuplicateCountQueryOptions(), ...refreshing(allowed, isSoundOn) });
  return noticeSource(count, allowed, duplicateNotices, appearing("tickets-duplicates"));
}

export function useNegativeStockNotices(membership: Membership): NoticeSource {
  const allowed = hasPermission(membership, "stock_balance:read");
  const isSoundOn = useNoticeSoundOn();
  const count = useQuery({
    ...stockBalanceListQueryOptions(NEGATIVE_COUNT_PARAMS),
    ...refreshing(allowed, isSoundOn),
    select: (page) => page.meta.total,
  });
  return noticeSource(count, allowed, negativeNotices, appearing("stock-negative"));
}
