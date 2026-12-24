import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { BUSY_CODE, isApiError } from "@/lib/api/api-error";
import { api, COMPANY_HEADER, dataOf } from "@/lib/api/client";

import { dashboardKeys, type CompanyId } from "./keys";
import type {
  Card,
  CardFormat,
  CardValue,
  Catalog,
  ChartAnswer,
  ChartCard,
  Dashboard,
  DashboardValues,
  Formula,
  LayoutInput,
} from "./types";

export const BUSY_RETRY_MS = 2_000;
export const NOT_EMPTY_CODE = "dashboard_not_empty";

export const PREVIEW_CARD_ID = "00000000-0000-4000-8000-000000000000";
export const PREVIEW_TITLE = "Prévia";

export function isBusy(error: unknown): boolean {
  return isApiError(error) && error.code === BUSY_CODE;
}

export function isConflict(error: unknown): boolean {
  return isApiError(error) && error.status === 409 && error.code === "conflict";
}

export function isNotEmpty(error: unknown): boolean {
  return isApiError(error) && error.code === NOT_EMPTY_CODE;
}

export const evaluation = {
  retry: (failures: number, error: unknown) => failures < 1 && isBusy(error),
  retryDelay: BUSY_RETRY_MS,
} as const;

export const readOnce = {
  refetchOnWindowFocus: false,
  refetchOnReconnect: false,
} as const;

export function companyHeaders(companyId: CompanyId) {
  return companyId ? { [COMPANY_HEADER]: companyId } : undefined;
}

export function useCompanyId(): CompanyId {
  return useActiveCompany()?.company.id;
}

async function fetchDashboard(companyId: CompanyId, signal?: AbortSignal): Promise<Dashboard> {
  return dataOf(await api.GET("/dashboard", { signal, headers: companyHeaders(companyId) })).data;
}

async function fetchValues(companyId: CompanyId, signal?: AbortSignal): Promise<DashboardValues> {
  return dataOf(await api.GET("/dashboard/values", { signal, headers: companyHeaders(companyId) })).data;
}

async function fetchCatalog(companyId: CompanyId, signal?: AbortSignal): Promise<Catalog> {
  return dataOf(await api.GET("/dashboard/catalog", { signal, headers: companyHeaders(companyId) })).data;
}

async function previewCard(
  companyId: CompanyId,
  body: { card: Card } | { card_id: string },
  signal?: AbortSignal,
): Promise<CardValue> {
  return dataOf(await api.POST("/dashboard/preview", { body, signal, headers: companyHeaders(companyId) })).data;
}

export function useDashboard() {
  const companyId = useCompanyId();
  return useQuery({
    queryKey: dashboardKeys.layout(companyId),
    queryFn: ({ signal }) => fetchDashboard(companyId, signal),
    staleTime: 0,
    ...readOnce,
  });
}

export function useDashboardValues(enabled: boolean) {
  const companyId = useCompanyId();
  return useQuery({
    queryKey: dashboardKeys.values(companyId),
    queryFn: ({ signal }) => fetchValues(companyId, signal),
    enabled,
    staleTime: 0,
    ...evaluation,
    ...readOnce,
  });
}

export function useCatalog(enabled = true) {
  const companyId = useCompanyId();
  return useQuery({
    queryKey: dashboardKeys.catalog(companyId),
    queryFn: ({ signal }) => fetchCatalog(companyId, signal),
    enabled,
    ...readOnce,
  });
}

export function usePreview(formula: Formula | null, format: CardFormat) {
  const companyId = useCompanyId();
  return useQuery({
    queryKey: dashboardKeys.preview(companyId, formula, format),
    queryFn: ({ signal }) =>
      previewCard(
        companyId,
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
  const companyId = useCompanyId();
  return {
    storeLayout(dashboard: Dashboard) {
      queryClient.setQueryData(dashboardKeys.layout(companyId), dashboard);
    },
    storeChart(card: ChartCard, answer: ChartAnswer) {
      queryClient.setQueryData<ChartAnswer>(dashboardKeys.chart(companyId, card), answer);
    },
    storeValue(cardId: string, value: CardValue | null) {
      queryClient.setQueryData<DashboardValues>(dashboardKeys.values(companyId), (values) =>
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
      await queryClient.cancelQueries({ queryKey: dashboardKeys.layout(companyId) });
      return queryClient.fetchQuery({
        queryKey: dashboardKeys.layout(companyId),
        queryFn: ({ signal }) => fetchDashboard(companyId, signal),
        staleTime: 0,
      });
    },
  };
}

export function useSaveDashboard() {
  const companyId = useCompanyId();
  const cache = useDashboardCache();
  return useMutation({
    mutationFn: async (body: LayoutInput) => dataOf(await api.PUT("/dashboard", { body, headers: companyHeaders(companyId) })).data,
    onSuccess: cache.storeLayout,
  });
}

export function useResetDashboard() {
  const companyId = useCompanyId();
  const cache = useDashboardCache();
  return useMutation({
    mutationFn: async (version: number) =>
      dataOf(await api.DELETE("/dashboard", { body: { version }, headers: companyHeaders(companyId) })).data,
    onSuccess: cache.storeLayout,
  });
}

export function useSuggestCards() {
  const companyId = useCompanyId();
  const cache = useDashboardCache();
  return useMutation({
    mutationFn: async (version: number) =>
      dataOf(await api.POST("/dashboard/suggestions", { body: { version }, headers: companyHeaders(companyId) })),
    onSuccess: ({ data }) => cache.storeLayout(data),
  });
}

export function useRetryCard() {
  const companyId = useCompanyId();
  const cache = useDashboardCache();
  return useMutation({
    mutationFn: (cardId: string) => previewCard(companyId, { card_id: cardId }),
    onSuccess: (value, cardId) => cache.storeValue(cardId, value),
    ...evaluation,
  });
}
