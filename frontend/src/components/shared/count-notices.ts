import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import {
  newestAndTotal,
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
import { canSeeScaleReviewCounter } from "@/lib/records/scale-review-summary";
import { useSingleDiscountTicketsQuery } from "@/lib/records/single-discount-tickets";
import {
  NEGATIVE_NOTICE_PARAMS,
  dismissNegativeBalances,
  stockBalanceListQueryOptions,
  type StockBalance,
  type StockBalancePage,
} from "@/lib/records/stock-balances";
import { STOCK_BALANCES_PATH, TICKETS_PATH } from "@/lib/routes";

export const COUNT_REFRESH_MS = 300_000;
export const DISMISS_TEXTS = {
  done: "Aviso escondido para você.",
  failed: "Não foi possível esconder o aviso. Tente de novo.",
} as const;
const SINGLE_DISCOUNT = "tickets-single-discount";
const NEGATIVE = "stock-negative";
const OWN_NEGATIVE_TITLE = "Estoque da companhia abaixo de zero";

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

function singleDiscountNotices(count: number): AppNotice[] {
  if (count === 0) return [];
  return [
    {
      id: SINGLE_DISCOUNT,
      category: "tickets",
      title: count === 1 ? "Ticket com desconto para conferir" : "Tickets com desconto para conferir",
      detail: "Confira se não faltou algum",
      count,
      href: `${TICKETS_PATH}?desconto=conferir&periodo=todos`,
    },
  ];
}

function isOwn({ owner_id }: StockBalance): boolean {
  return owner_id === null;
}

function balanceKey({ product_id, owner_id, harvest_id }: StockBalance): string {
  return [product_id, owner_id, harvest_id].join(":");
}

function negativeNotices({ data, meta: { total } }: StockBalancePage, dismiss: () => Promise<boolean>): AppNotice[] {
  if (total === 0) return [];
  return [
    {
      id: NEGATIVE,
      category: "stock",
      title: total === 1 ? "Saldo negativo" : "Saldos negativos",
      detail: data.some(isOwn) ? "O estoque da companhia está abaixo de zero" : "Há saldo abaixo de zero",
      count: total,
      href: `${STOCK_BALANCES_PATH}?negativo=sim&safra=${ALL_HARVESTS_PARAM}`,
      dismiss,
    },
  ];
}

function negativeSignals({ data, meta: { total } }: StockBalancePage, readAt: number): NoticeSignal[] {
  const isWhole = data.length >= total;
  const own = data.filter(isOwn);
  const others = data.filter((balance) => !isOwn(balance));
  const signal = { tone: "notice", readAt, toastFor: NEGATIVE } as const;
  return [
    { ...signal, id: NEGATIVE, count: total - own.length, items: isWhole ? others.map(balanceKey) : undefined },
    {
      ...signal,
      id: `${NEGATIVE}-own`,
      count: own.length,
      items: isWhole ? own.map(balanceKey) : undefined,
      toastTitle: OWN_NEGATIVE_TITLE,
    },
  ];
}

export function useSingleDiscountNotices(kind: CompanyKind, membership: Membership): NoticeSource {
  const allowed = canSeeScaleReviewCounter(kind, membership);
  const isSoundOn = useNoticeSoundOn();
  const waiting = useSingleDiscountTicketsQuery(allowed, isSoundOn);
  return noticeSource(
    waiting,
    allowed,
    ({ total }) => singleDiscountNotices(total),
    ({ total, newestAt }, readAt) => [
      {
        id: SINGLE_DISCOUNT,
        count: newestAndTotal(newestAt, total),
        tone: "notice",
        readAt,
        toastFor: SINGLE_DISCOUNT,
      },
    ],
  );
}

export function useNegativeStockNotices(membership: Membership): NoticeSource {
  const allowed = hasPermission(membership, "stock_balance:read");
  const isSoundOn = useNoticeSoundOn();
  const queryClient = useQueryClient();
  const { queryKey } = stockBalanceListQueryOptions(NEGATIVE_NOTICE_PARAMS);
  const hiding = useMutation({
    mutationFn: dismissNegativeBalances,
    onSuccess: () => toast.success(DISMISS_TEXTS.done),
    onError: () => toast.error(DISMISS_TEXTS.failed),
    onSettled: () => queryClient.invalidateQueries({ queryKey }),
  });
  const dismiss = (seen: readonly StockBalance[]) =>
    hiding.mutateAsync(seen).then(
      () => true,
      () => false,
    );
  const balances = useQuery({
    ...stockBalanceListQueryOptions(NEGATIVE_NOTICE_PARAMS),
    ...refreshing(allowed, isSoundOn),
  });
  return noticeSource(
    balances,
    allowed,
    (page) => negativeNotices(page, () => dismiss(page.data)),
    negativeSignals,
  );
}
