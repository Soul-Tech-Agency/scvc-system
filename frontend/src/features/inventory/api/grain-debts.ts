import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { movementKeys } from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";

type Schemas = components["schemas"];

type ProductUnitValue = "kilogram" | "liter" | "unit";

export type GrainDebt = Omit<Schemas["GrainDebtData"], "unit"> & { unit: ProductUnitValue };

export type PageMeta = Schemas["PageMeta"];

export type GrainDebtPage = { data: GrainDebt[]; meta: PageMeta };

export type GrainDebtSummaryRow = Omit<Schemas["GrainDebtSummaryData"], "unit"> & {
  unit: ProductUnitValue;
};

export type GrainDebtHistoryAction = Schemas["GrainDebtHistoryActionData"];

export type GrainDebtHistorySource =
  | Schemas["GrainDebtHistorySourceData"]
  | "delivery"
  | "correction_from_partner"
  | "manual"
  | "sale";

export type GrainDebtReversal = Schemas["GrainDebtReversedData"];

export type GrainDebtHistoryEntry = Omit<Schemas["GrainDebtHistoryEntryData"], "unit" | "source"> & {
  unit: ProductUnitValue;
  source: GrainDebtHistorySource | null;
};

export type GrainDebtHistoryPage = { data: GrainDebtHistoryEntry[]; meta: PageMeta };

export type GrainDebtAction = GrainDebtHistoryEntry;

export type GrainDebtListParams = NonNullable<
  operations["inventory_grain_debt_list"]["parameters"]["query"]
>;

export type GrainDebtHistoryParams = NonNullable<
  operations["inventory_grain_debt_history"]["parameters"]["query"]
>;

export type ChargeGrainDebtBody = Schemas["ChargeGrainDebtBody"];

export const grainDebtKeys = {
  all: ["grain-debts"] as const,
  lists: () => [...grainDebtKeys.all, "list"] as const,
  list: (params: GrainDebtListParams) => [...grainDebtKeys.lists(), params] as const,
  summary: () => [...grainDebtKeys.all, "summary"] as const,
  histories: () => [...grainDebtKeys.all, "history"] as const,
  history: (params: GrainDebtHistoryParams) => [...grainDebtKeys.histories(), params] as const,
  boardPrice: (productId: string, at: string) =>
    [...grainDebtKeys.all, "board-price", productId, at] as const,
};

export async function fetchGrainDebts(
  params: GrainDebtListParams,
  signal?: AbortSignal,
): Promise<GrainDebtPage> {
  return dataOf(
    await api.GET("/grain-debts", { params: { query: params }, signal }),
  ) as GrainDebtPage;
}

export async function fetchGrainDebtSummary(signal?: AbortSignal): Promise<GrainDebtSummaryRow[]> {
  return dataOf(await api.GET("/grain-debts/summary", { signal })).data as GrainDebtSummaryRow[];
}

export async function fetchGrainDebtHistory(
  params: GrainDebtHistoryParams,
  signal?: AbortSignal,
): Promise<GrainDebtHistoryPage> {
  return dataOf(
    await api.GET("/grain-debts/history", { params: { query: params }, signal }),
  ) as GrainDebtHistoryPage;
}

export async function chargeGrainDebt(body: ChargeGrainDebtBody): Promise<GrainDebtAction> {
  return dataOf(await api.POST("/grain-debts/charge", { body })).data as GrainDebtAction;
}

type BoardPrice = Schemas["BoardPriceData"];

export async function fetchBoardPriceAt(
  productId: string,
  at: string,
  signal?: AbortSignal,
): Promise<BoardPrice | null> {
  const page = dataOf(
    await api.GET("/board-prices", {
      params: { query: { product_id: productId, in_effect_at: at, per_page: 1 } },
      signal,
    }),
  );
  return page.data.find((price) => price.product_id === productId) ?? null;
}

export function grainDebtListQueryOptions(params: GrainDebtListParams) {
  return queryOptions({
    queryKey: grainDebtKeys.list(params),
    queryFn: ({ signal }) => fetchGrainDebts(params, signal),
  });
}

export function useGrainDebts(params: GrainDebtListParams) {
  return useQuery({ ...grainDebtListQueryOptions(params), placeholderData: keepPreviousData });
}

export function useGrainDebtSummary() {
  return useQuery({
    queryKey: grainDebtKeys.summary(),
    queryFn: ({ signal }) => fetchGrainDebtSummary(signal),
  });
}

export function useGrainDebtHistory(params: GrainDebtHistoryParams, { enabled = true } = {}) {
  return useQuery({
    queryKey: grainDebtKeys.history(params),
    queryFn: ({ signal }) => fetchGrainDebtHistory(params, signal),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useBoardPriceAt(productId: string, at: string, { enabled = true } = {}) {
  return useQuery({
    queryKey: grainDebtKeys.boardPrice(productId, at),
    queryFn: ({ signal }) => fetchBoardPriceAt(productId, at, signal),
    enabled,
    retry: false,
  });
}

export function useChargeGrainDebt() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: chargeGrainDebt,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: grainDebtKeys.lists() }),
        queryClient.invalidateQueries({ queryKey: grainDebtKeys.summary() }),
        queryClient.invalidateQueries({ queryKey: grainDebtKeys.histories() }),
        queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
        queryClient.invalidateQueries({ queryKey: movementKeys.all }),
      ]),
  });
}

export function useRefreshGrainDebts() {
  const queryClient = useQueryClient();
  return () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: grainDebtKeys.lists() }),
      queryClient.invalidateQueries({ queryKey: grainDebtKeys.summary() }),
    ]);
}
