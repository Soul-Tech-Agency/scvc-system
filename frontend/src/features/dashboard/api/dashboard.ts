import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { BUSY_CODE, isApiError } from "@/lib/api/api-error";
import { API_BASE_URL, createApiClient, dataOf } from "@/lib/api/client";

import { dashboardKeys } from "./keys";
import type { paths } from "./schema";
import type { Card, CardFormat, CardValue, Catalog, Dashboard, DashboardValues, Formula } from "./types";

export const BUSY_RETRY_MS = 2_000;
export const NOT_EMPTY_CODE = "dashboard_not_empty";

const PREVIEW_CARD_ID = "00000000-0000-4000-8000-000000000000";
const PREVIEW_TITLE = "Prévia";

const dashboardApi = createApiClient<paths>(API_BASE_URL);

export function isBusy(error: unknown): boolean {
  return isApiError(error) && error.code === BUSY_CODE;
}

export function isConflict(error: unknown): boolean {
  return isApiError(error) && error.status === 409 && error.code === "conflict";
}

export function isNotEmpty(error: unknown): boolean {
  return isApiError(error) && error.code === NOT_EMPTY_CODE;
}

const evaluation = {
  retry: (failures: number, error: unknown) => failures < 1 && isBusy(error),
  retryDelay: BUSY_RETRY_MS,
} as const;

const readOnce = {
  refetchOnWindowFocus: false,
  refetchOnReconnect: false,
} as const;

async function fetchDashboard(signal?: AbortSignal): Promise<Dashboard> {
  return dataOf(await dashboardApi.GET("/dashboard", { signal })).data;
}

async function fetchValues(signal?: AbortSignal): Promise<DashboardValues> {
  return dataOf(await dashboardApi.GET("/dashboard/values", { signal })).data;
}

async function fetchCatalog(signal?: AbortSignal): Promise<Catalog> {
  return dataOf(await dashboardApi.GET("/dashboard/catalog", { signal })).data;
}

async function previewCard(
  body: { card: Card } | { card_id: string },
  signal?: AbortSignal,
): Promise<CardValue> {
  return dataOf(await dashboardApi.POST("/dashboard/preview", { body, signal })).data;
}

export function useDashboard() {
  return useQuery({
    queryKey: dashboardKeys.layout(),
    queryFn: ({ signal }) => fetchDashboard(signal),
    staleTime: 0,
    ...readOnce,
  });
}

export function useDashboardValues(enabled: boolean) {
  return useQuery({
    queryKey: dashboardKeys.values(),
    queryFn: ({ signal }) => fetchValues(signal),
    enabled,
    staleTime: 0,
    ...evaluation,
    ...readOnce,
  });
}

export function useCatalog(enabled = true) {
  return useQuery({
    queryKey: dashboardKeys.catalog(),
    queryFn: ({ signal }) => fetchCatalog(signal),
    enabled,
    ...readOnce,
  });
}

export function usePreview(formula: Formula | null, format: CardFormat) {
  return useQuery({
    queryKey: dashboardKeys.preview(formula, format),
    queryFn: ({ signal }) =>
      previewCard(
        {
          card: {
            id: PREVIEW_CARD_ID,
            kind: "number",
            title: PREVIEW_TITLE,
            width: 1,
            format,
            formula: formula as Formula,
          },
        },
        signal,
      ),
    enabled: formula !== null,
    staleTime: 0,
    gcTime: 0,
    placeholderData: keepPreviousData,
    ...evaluation,
    ...readOnce,
  });
}

export function useDashboardCache() {
  const queryClient = useQueryClient();
  return {
    storeLayout(dashboard: Dashboard) {
      queryClient.setQueryData(dashboardKeys.layout(), dashboard);
    },
    storeValue(cardId: string, value: CardValue | null) {
      queryClient.setQueryData<DashboardValues>(dashboardKeys.values(), (values) =>
        values
          ? {
              ...values,
              cards: [
                ...values.cards.filter((card) => card.id !== cardId),
                ...(value ? [{ ...value, id: cardId }] : []),
              ],
            }
          : values,
      );
    },
    async reloadLayout(): Promise<Dashboard> {
      await queryClient.cancelQueries({ queryKey: dashboardKeys.layout() });
      return queryClient.fetchQuery({
        queryKey: dashboardKeys.layout(),
        queryFn: ({ signal }) => fetchDashboard(signal),
        staleTime: 0,
      });
    },
  };
}

export function useSaveDashboard() {
  const cache = useDashboardCache();
  return useMutation({
    mutationFn: async (body: Dashboard) => dataOf(await dashboardApi.PUT("/dashboard", { body })).data,
    onSuccess: cache.storeLayout,
  });
}

export function useResetDashboard() {
  const cache = useDashboardCache();
  return useMutation({
    mutationFn: async (version: number) =>
      dataOf(await dashboardApi.DELETE("/dashboard", { body: { version } })).data,
    onSuccess: cache.storeLayout,
  });
}

export function useSuggestCards() {
  const cache = useDashboardCache();
  return useMutation({
    mutationFn: async (version: number) =>
      dataOf(await dashboardApi.POST("/dashboard/suggestions", { body: { version } })),
    onSuccess: ({ data }) => cache.storeLayout(data),
  });
}

export function useRetryCard() {
  const cache = useDashboardCache();
  return useMutation({
    mutationFn: (cardId: string) => previewCard({ card_id: cardId }),
    onSuccess: (value, cardId) => cache.storeValue(cardId, value),
    ...evaluation,
  });
}
