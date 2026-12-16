import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { API_BASE_URL, api, createApiClient, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { movementKeys } from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";

type ProductUnitValue = "kilogram" | "liter" | "unit";

export type GrainDebt = {
  owner_id: string;
  owner_name: string | null;
  owner_is_shareholder: boolean;
  product_id: string;
  product_name: string;
  category: string;
  unit: ProductUnitValue;
  is_residue: boolean;
  harvest_id: string | null;
  harvest_name: string | null;
  open_quantity: number;
  status: "open";
  actions: { charge: boolean; offset: boolean; waive: boolean };
};

export type PageMeta = { page: number; per_page: number; total: number };

export type GrainDebtPage = { data: GrainDebt[]; meta: PageMeta };

export type GrainDebtSummaryRow = {
  product_id: string;
  product_name: string;
  category: string;
  unit: ProductUnitValue;
  open_quantity: number;
  system_total_quantity: number;
};

export type GrainDebtHistoryAction = "charged" | "waived" | "paid_with_grain" | "covered";

export type GrainDebtHistorySource =
  | "offset"
  | "delivery"
  | "correction_from_partner"
  | "manual"
  | "sale";

export type GrainDebtReversal = {
  at: string;
  by_name: string | null;
  reason: string | null;
  reversal_movement_id: string;
};

export type GrainDebtHistoryEntry = {
  action_id: string | null;
  action: GrainDebtHistoryAction;
  source: GrainDebtHistorySource | null;
  occurred_at: string;
  user_name: string | null;
  owner_id: string;
  owner_name: string | null;
  product_id: string;
  product_name: string;
  category: string;
  unit: ProductUnitValue;
  harvest_id: string | null;
  harvest_name: string | null;
  from_harvest_id: string | null;
  from_harvest_name: string | null;
  quantity: number;
  price_per_sack: number | null;
  value: number | null;
  title_id: string | null;
  reason: string | null;
  reference_price_per_sack: number | null;
  reference_value: number | null;
  ticket_id: string | null;
  ticket_code: string | null;
  movement_id: string;
  reversed: GrainDebtReversal | null;
};

export type GrainDebtHistoryPage = { data: GrainDebtHistoryEntry[]; meta: PageMeta };

export type GrainDebtAction = {
  id: string;
  kind: "charge" | "waive" | "offset";
  owner_id: string;
  product_id: string;
  harvest_id: string | null;
  from_harvest_id?: string | null;
  quantity: number;
  price_per_sack?: number | null;
  due_on?: string | null;
  reference_board_price_id?: string | null;
  reference_price_per_sack?: number | null;
  reference_value?: number | null;
  reason?: string | null;
  movement_id: string;
  created_by_name: string | null;
  created_at: string;
  reversed?: GrainDebtReversal | null;
};

export type GrainDebtListParams = {
  product_id?: string;
  owner_id?: string;
  harvest_id?: string;
  page?: number;
  per_page?: number;
};

export type GrainDebtHistoryParams = {
  from?: string;
  to?: string;
  product_id?: string;
  owner_id?: string;
  action?: GrainDebtHistoryAction;
  page?: number;
  per_page?: number;
};

export type ChargeGrainDebtBody = {
  owner_id: string;
  product_id: string;
  harvest_id: string | null;
  quantity: number;
  price_per_sack: number;
  expected_open_quantity: number;
  due_on: string;
  confirmed: true;
};

type NoParams = { query?: never; header?: never; path?: never; cookie?: never };

type JsonResponse<T> = { headers: { [name: string]: unknown }; content: { "application/json": T } };

type GrainDebtPaths = {
  "/grain-debts": {
    parameters: NoParams;
    get: {
      parameters: { query?: GrainDebtListParams; header?: never; path?: never; cookie?: never };
      responses: { 200: JsonResponse<GrainDebtPage> };
    };
  };
  "/grain-debts/summary": {
    parameters: NoParams;
    get: {
      parameters: NoParams;
      responses: { 200: JsonResponse<{ data: GrainDebtSummaryRow[] }> };
    };
  };
  "/grain-debts/history": {
    parameters: NoParams;
    get: {
      parameters: { query?: GrainDebtHistoryParams; header?: never; path?: never; cookie?: never };
      responses: { 200: JsonResponse<GrainDebtHistoryPage> };
    };
  };
  "/grain-debts/charge": {
    parameters: NoParams;
    post: {
      parameters: NoParams;
      requestBody: { content: { "application/json": ChargeGrainDebtBody } };
      responses: { 201: JsonResponse<{ data: GrainDebtAction }> };
    };
  };
};

const grainDebtApi = createApiClient<GrainDebtPaths>(API_BASE_URL);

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
  return dataOf(await grainDebtApi.GET("/grain-debts", { params: { query: params }, signal }));
}

export async function fetchGrainDebtSummary(signal?: AbortSignal): Promise<GrainDebtSummaryRow[]> {
  return dataOf(await grainDebtApi.GET("/grain-debts/summary", { signal })).data;
}

export async function fetchGrainDebtHistory(
  params: GrainDebtHistoryParams,
  signal?: AbortSignal,
): Promise<GrainDebtHistoryPage> {
  return dataOf(
    await grainDebtApi.GET("/grain-debts/history", { params: { query: params }, signal }),
  );
}

export async function chargeGrainDebt(body: ChargeGrainDebtBody): Promise<GrainDebtAction> {
  return dataOf(await grainDebtApi.POST("/grain-debts/charge", { body })).data;
}

type BoardPrice = components["schemas"]["BoardPriceData"];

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
