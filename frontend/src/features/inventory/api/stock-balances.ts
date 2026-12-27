import { keepPreviousData, useQuery } from "@tanstack/react-query";

import {
  stockBalanceListQueryOptions,
  type StockBalance,
  type StockBalanceListParams,
} from "@/lib/records/stock-balances";

import { ownerApiParams } from "../lib/stock-params";

export const OWNER_BALANCES_PAGE_SIZE = 100;

export function useStockBalances(params: StockBalanceListParams) {
  return useQuery({ ...stockBalanceListQueryOptions(params), placeholderData: keepPreviousData });
}

export const NEGATIVE_COUNT_PARAMS: StockBalanceListParams = {
  negative: true,
  exclude_closed_harvests: true,
  per_page: 1,
};

export function useNegativeBalanceCount() {
  return useQuery({
    ...stockBalanceListQueryOptions(NEGATIVE_COUNT_PARAMS),
    select: (page) => page.meta.total,
  });
}

export function ownerBalancesParams(productId: string, owner: string): StockBalanceListParams {
  return {
    product_id: productId,
    per_page: OWNER_BALANCES_PAGE_SIZE,
    ...ownerApiParams(owner),
  };
}

export function useOwnerBalances(
  productId: string | null,
  owner: string | null,
  { enabled = true } = {},
) {
  return useQuery({
    ...stockBalanceListQueryOptions(ownerBalancesParams(productId ?? "", owner ?? "")),
    enabled: enabled && productId !== null && owner !== null && owner !== "",
  });
}

export function balanceIn(
  balances: readonly StockBalance[] | undefined,
  harvestId: string | null,
): StockBalance | null {
  return balances?.find((balance) => balance.harvest_id === harvestId) ?? null;
}
