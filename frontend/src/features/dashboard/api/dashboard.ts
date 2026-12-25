import { keepPreviousData, skipToken, useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { BUSY_CODE, isApiError } from "@/lib/api/api-error";
import { api, COMPANY_HEADER, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import type { ChartAnswer, ReadyChart } from "./chart-types";
import { dashboardKeys, type CompanyId } from "./keys";
import type { Card, CardFormat, CardValue, Catalog, Dashboard, DashboardValues, Formula, LayoutInput } from "./types";

export const BUSY_RETRY_MS = 2_000;
const NOT_EMPTY_CODE = "dashboard_not_empty";

const PREVIEW_CARD_ID = "00000000-0000-4000-8000-000000000000";
const PREVIEW_TITLE = "Prévia";

export function isBusy(error: unknown): boolean {
  return isApiError(error) && error.code === BUSY_CODE;
}

export function isConflict(error: unknown): boolean {
  return isApiError(error) && error.status === 409 && error.code === "conflict";
}

function isNotEmpty(error: unknown): boolean {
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

function companyHeaders(companyId: CompanyId) {
  return companyId ? { [COMPANY_HEADER]: companyId } : undefined;
}

function useCompanyId(): CompanyId {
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
  body: { card: Card; uses?: Card[] } | { card_id: string },
  signal?: AbortSignal,
): Promise<CardValue> {
  return dataOf(await api.POST("/dashboard/preview", { body, signal, headers: companyHeaders(companyId) })).data;
}

async function previewChart(
  companyId: CompanyId,
  body: components["schemas"]["DashboardChartPreviewInput"],
  signal?: AbortSignal,
): Promise<ChartAnswer> {
  return dataOf(await api.POST("/dashboard/charts/preview", { body, signal, headers: companyHeaders(companyId) }));
}

export type ChartRequest = { key: string; cardId: string; isHistory: boolean; content: unknown; preview?: ReadyChart };

export function useChartQueries(requests: readonly ChartRequest[], layoutVersion: number) {
  const companyId = useCompanyId();
  return useQueries({
    queries: requests.map(({ cardId, content, preview }) => ({
      queryKey: preview
        ? [...dashboardKeys.chartPreview(companyId, preview), cardId]
        : dashboardKeys.chart(companyId, cardId, content),
      queryFn: async ({ signal }: { signal: AbortSignal }) => {
        const answer = await previewChart(
          companyId,
          preview
            ? { card: { id: cardId, kind: "chart", title: PREVIEW_TITLE, width: 2, ready: preview } }
            : { card_id: cardId },
          signal,
        );
        return { ...answer, isAhead: !preview && answer.meta.version > layoutVersion };
      },
      enabled: false,
      staleTime: 0,
      ...(preview ? { gcTime: 0 } : {}),
      ...evaluation,
      ...readOnce,
    })),
  });
}

export function useChartPreview(ready: ReadyChart | null) {
  const companyId = useCompanyId();
  return useQuery({
    queryKey: dashboardKeys.chartPreview(companyId, ready),
    queryFn: ready
      ? ({ signal }) =>
          previewChart(
            companyId,
            { card: { id: PREVIEW_CARD_ID, kind: "chart", title: PREVIEW_TITLE, width: 2, ready } },
            signal,
          )
      : skipToken,
    staleTime: 0,
    gcTime: 0,
    ...evaluation,
    ...readOnce,
  });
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

function previewInput({ id, format, formula }: Pick<Card, "id" | "format" | "formula">): Card {
  return { id, kind: "number", title: PREVIEW_TITLE, width: 1, format, formula };
}

const previewOptions = { staleTime: 0, gcTime: 0, ...evaluation, ...readOnce } as const;

export function usePreview(formula: Formula | null, format: CardFormat, uses: Card[] = [], cardId = PREVIEW_CARD_ID) {
  const companyId = useCompanyId();
  return useQuery({
    queryKey: dashboardKeys.preview(companyId, formula, format, uses),
    queryFn: ({ signal }) =>
      previewCard(
        companyId,
        {
          card: previewInput({ id: cardId, format, formula: formula as Formula }),
          ...(uses.length > 0 ? { uses } : {}),
        },
        signal,
      ),
    enabled: formula !== null,
    placeholderData: keepPreviousData,
    ...previewOptions,
  });
}

export function usePreviews(asked: readonly { card: Card; uses: readonly Card[]; enabled: boolean }[]) {
  const companyId = useCompanyId();
  return useQueries({
    queries: asked.map(({ card, uses, enabled }) => {
      const used = uses.map(previewInput);
      return {
        queryKey: [...dashboardKeys.preview(companyId, card.formula, card.format, used), card.id],
        queryFn: ({ signal }: { signal: AbortSignal }) =>
          previewCard(companyId, { card: previewInput(card), ...(used.length > 0 ? { uses: used } : {}) }, signal),
        enabled,
        ...previewOptions,
      };
    }),
  });
}

export function useDashboardCache() {
  const queryClient = useQueryClient();
  const companyId = useCompanyId();
  return {
    storeLayout(dashboard: Dashboard) {
      queryClient.setQueryData(dashboardKeys.layout(companyId), dashboard);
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
        networkMode: "always",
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

export function useRestoreDashboard() {
  const companyId = useCompanyId();
  const cache = useDashboardCache();
  return useMutation({
    mutationFn: async (version: number) =>
      dataOf(
        await api.POST("/dashboard/suggestions", {
          body: { version, replace: true },
          headers: companyHeaders(companyId),
        }),
      ),
    onSuccess: ({ data }) => cache.storeLayout(data),
    networkMode: "always",
  });
}

export function useReadyDashboard(version: number | null) {
  const companyId = useCompanyId();
  const cache = useDashboardCache();
  return useQuery({
    queryKey: dashboardKeys.ready(companyId, version),
    queryFn:
      version === null
        ? skipToken
        : async () => {
            try {
              const { data, meta } = dataOf(
                await api.POST("/dashboard/suggestions", { body: { version }, headers: companyHeaders(companyId) }),
              );
              cache.storeLayout(data);
              return { filled: data.cards.length > 0, truncated: meta.truncated };
            } catch (error) {
              if (!isNotEmpty(error) && !isConflict(error)) throw error;
              const current = await cache.reloadLayout();
              if (current.cards.length === 0) throw error;
              return { filled: true, truncated: false };
            }
          },
    retry: false,
    networkMode: "always",
    staleTime: 0,
    gcTime: 0,
    ...readOnce,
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
