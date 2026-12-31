import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { ApiError, isApiError } from "@/lib/api/api-error";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { isEarlierRecordError, mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKeys } from "@/lib/api/register-key";
import type { components, operations } from "@/lib/api/schema";
import { harvestClosingKeys } from "@/lib/records/finance-keys";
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
  is_residue?: boolean;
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

export type OffsetGrainDebtBody = Schemas["OffsetGrainDebtBody"];

export type WaiveGrainDebtBody = Schemas["WaiveGrainDebtBody"];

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

export const CHARGE_GRAIN_DEBT_PATH = "/grain-debts/charge";

export function chargeFormOf(debt: Pick<GrainDebt, "owner_id" | "product_id" | "harvest_id">): string {
  return `${debt.owner_id}:${debt.product_id}:${debt.harvest_id ?? ""}`;
}

export async function chargeGrainDebt(
  body: ChargeGrainDebtBody,
  key: string,
  companyId?: string,
): Promise<{ action: GrainDebtAction; ownStockLeft: number | null; alreadySaved: boolean }> {
  const result = await api.POST(CHARGE_GRAIN_DEBT_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  const { data, negative_balances } = dataOf(result);
  return {
    action: data as GrainDebtAction,
    ownStockLeft: negative_balances?.[0]?.quantity ?? null,
    alreadySaved: result.response.status === 200,
  };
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

function refreshAfterCharge(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: grainDebtKeys.lists() }),
    queryClient.invalidateQueries({ queryKey: grainDebtKeys.summary() }),
    queryClient.invalidateQueries({ queryKey: grainDebtKeys.histories() }),
    queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }),
    queryClient.invalidateQueries({ queryKey: movementKeys.all }),
    queryClient.invalidateQueries({ queryKey: harvestClosingKeys.all }),
  ]);
}

export function useChargeGrainDebt() {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(CHARGE_GRAIN_DEBT_PATH);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: ChargeGrainDebtBody & { answerLost?: boolean }) => {
      const { companyId, send } = keyOf(chargeFormOf(body));
      const open = String(body.expected_open_quantity);
      return send(async (key, openThen) => {
        try {
          return refuseUnexpectedRepeat(await chargeGrainDebt(body, key, companyId), answerLost);
        } catch (error) {
          if (!isApiError(error) || !isEarlierRecordError(error.code)) throw error;
          const { status, code, message } = error;
          throw new ApiError({ status, code, message, details: { readBeforeCharge: openThen === open } });
        }
      }, open);
    },
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refreshAfterCharge(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
    onSuccess: () => refreshAfterCharge(queryClient),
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

export function useOffsetGrainDebt() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: OffsetGrainDebtBody) =>
      dataOf(await api.POST("/grain-debts/offset", { body })).data as GrainDebtAction,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSuccess: () => refreshAfterCharge(queryClient),
  });
}

export function useWaiveGrainDebt() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (body: WaiveGrainDebtBody) =>
      dataOf(await api.POST("/grain-debts/waive", { body })).negative_balances?.[0]?.quantity ?? null,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSuccess: () => refreshAfterCharge(queryClient),
  });
}

export function useReverseGrainDebtWaiver() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ actionId, reason }: { actionId: string; reason: string }) =>
      dataOf(
        await api.POST("/grain-debts/waivers/{action_id}/reverse", {
          params: { path: { action_id: actionId } },
          body: { reason },
        }),
      ),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSuccess: () => refreshAfterCharge(queryClient),
  });
}

export function useReverseGrainDebtOffset() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (movementId: string) =>
      dataOf(await api.POST("/movements/{id}/reverse", { params: { path: { id: movementId } } })),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSuccess: () => refreshAfterCharge(queryClient),
  });
}

export function useReverseGrainDebtCharge() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ movementId, reason }: { movementId: string; reason: string }) =>
      dataOf(
        await api.POST("/movements/{id}/reverse", {
          params: { path: { id: movementId } },
          body: { reason },
        }),
      ),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSuccess: () => refreshAfterCharge(queryClient),
  });
}
