import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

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
import { singleDiscountCountQueryOptions } from "@/lib/records/single-discount-tickets";
import {
  NEGATIVE_NOTICE_PARAMS,
  dismissNegativeBalances,
  stockBalanceListQueryOptions,
  type StockBalance,
} from "@/lib/records/stock-balances";
import { STOCK_BALANCES_PATH, TICKETS_PATH } from "@/lib/routes";

export const COUNT_REFRESH_MS = 300_000;
export const DISMISS_TEXTS = {
  done: "Aviso escondido para você.",
  failed: "Não foi possível esconder o aviso. Tente de novo.",
} as const;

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

function singleDiscountNotices(count: number): AppNotice[] {
  if (count === 0) return [];
  return [
    {
      id: "tickets-single-discount",
      category: "tickets",
      title: count === 1 ? "Ticket com desconto para conferir" : "Tickets com desconto para conferir",
      detail: "Confira se não faltou algum",
      count,
      href: `${TICKETS_PATH}?desconto=conferir&periodo=todos`,
    },
  ];
}

function negativeNotices(count: number, dismiss: () => Promise<boolean>): AppNotice[] {
  if (count === 0) return [];
  return [
    {
      id: "stock-negative",
      category: "stock",
      title: count === 1 ? "Saldo negativo" : "Saldos negativos",
      detail: "Há saldo abaixo de zero",
      count,
      href: `${STOCK_BALANCES_PATH}?negativo=sim&safra=${ALL_HARVESTS_PARAM}`,
      dismiss,
    },
  ];
}

export function useDuplicateNotices(kind: CompanyKind, membership: Membership): NoticeSource {
  const allowed = canSeeScaleReviewCounter(kind, membership);
  const isSoundOn = useNoticeSoundOn();
  const count = useQuery({ ...possibleDuplicateCountQueryOptions(), ...refreshing(allowed, isSoundOn) });
  return noticeSource(count, allowed, duplicateNotices, appearing("tickets-duplicates"));
}

export function useSingleDiscountNotices(kind: CompanyKind, membership: Membership): NoticeSource {
  const allowed = canSeeScaleReviewCounter(kind, membership);
  const isSoundOn = useNoticeSoundOn();
  const count = useQuery({ ...singleDiscountCountQueryOptions(), ...refreshing(allowed, isSoundOn) });
  return noticeSource(count, allowed, singleDiscountNotices, () => []);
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
  const count = useQuery({
    ...stockBalanceListQueryOptions(NEGATIVE_NOTICE_PARAMS),
    ...refreshing(allowed, isSoundOn),
  });
  return noticeSource(
    count,
    allowed,
    ({ data, meta }) => negativeNotices(meta.total, () => dismiss(data)),
    ({ meta }, readAt) => appearing("stock-negative")(meta.total, readAt),
  );
}
