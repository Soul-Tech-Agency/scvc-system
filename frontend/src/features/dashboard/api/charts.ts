import { keepPreviousData, useQueries, useQuery, type UseQueryResult } from "@tanstack/react-query";
import { useCallback, useEffect, useEffectEvent, useRef, useState } from "react";

import { isApiError } from "@/lib/api/api-error";
import { api, dataOf } from "@/lib/api/client";

import {
  companyHeaders,
  evaluation,
  isBusy,
  PREVIEW_CARD_ID,
  PREVIEW_TITLE,
  readOnce,
  useCompanyId,
} from "./dashboard";
import { dashboardKeys, type CompanyId } from "./keys";
import type { ChartAnswer, ChartCard } from "./types";

export const CHART_KEPT_MS = 5 * 60_000;
export const SLOW_CHART_MS = 3_000;

const NEAR_THE_VIEW = "100% 0px";

export type ChartProblem = "busy" | "failed";

export type ChartView = {
  answer: ChartAnswer | undefined;
  problem: ChartProblem | null;
  error: Error | null;
  reading: boolean;
};

async function readChart(
  companyId: CompanyId,
  body: { card: ChartCard } | { card_id: string },
  askedVersion: number,
  signal?: AbortSignal,
): Promise<ChartAnswer> {
  const { data, meta } = dataOf(
    await api.POST("/dashboard/charts/preview", { body, signal, headers: companyHeaders(companyId) }),
  );
  return { value: data, version: meta.version, evaluatedAt: meta.evaluated_at, askedVersion };
}

function distanceToView(element: Element | undefined): number {
  if (!element) return Infinity;
  const { top, bottom } = element.getBoundingClientRect();
  return Math.max(0, top - window.innerHeight, -bottom);
}

function useNearView() {
  const [near, setNear] = useState<ReadonlySet<string>>(new Set());
  const elements = useRef(new Map<string, Element>());
  const observer = useRef<IntersectionObserver | null>(null);

  const change = useCallback((id: string, isNear: boolean) => {
    setNear((current) => {
      if (current.has(id) === isNear) return current;
      const next = new Set(current);
      if (isNear) next.add(id);
      else next.delete(id);
      return next;
    });
  }, []);

  const watch = useCallback(
    (id: string) => (element: Element | null) => {
      if (!element) return;
      elements.current.set(id, element);
      if (typeof IntersectionObserver === "undefined") {
        change(id, true);
      } else {
        observer.current ??= new IntersectionObserver(
          (entries) => {
            for (const entry of entries) {
              const id = (entry.target as HTMLElement).dataset.chart;
              if (id) change(id, entry.isIntersecting);
            }
          },
          { rootMargin: NEAR_THE_VIEW },
        );
        observer.current.observe(element);
      }
      return () => {
        observer.current?.unobserve(element);
        elements.current.delete(id);
        change(id, false);
      };
    },
    [change],
  );

  const distance = useCallback((id: string) => distanceToView(elements.current.get(id)), []);
  return { near, watch, distance };
}

type Retried = { at: number; problem: ChartProblem | null };

type Asked = { id: string; slow: boolean };

export function useCharts(
  cards: readonly ChartCard[],
  {
    layoutVersion,
    numbersRunning,
    onGone,
  }: { layoutVersion: number; numbersRunning: boolean; onGone: () => void },
) {
  const companyId = useCompanyId();
  const { near, watch, distance } = useNearView();
  const [openedAt] = useState(() => Date.now());
  const [refreshedAt, setRefreshedAt] = useState(0);
  const [retried, setRetried] = useState<Readonly<Record<string, Retried>>>({});
  const [asked, setAsked] = useState<readonly Asked[]>([]);
  const running = useRef(new Set<string>());

  const results: UseQueryResult<ChartAnswer>[] = useQueries({
    queries: cards.map((card) => ({
      queryKey: dashboardKeys.chart(companyId, card),
      queryFn: ({ signal }: { signal: AbortSignal }) =>
        readChart(companyId, { card_id: card.id }, layoutVersion, signal),
      enabled: false,
      gcTime: CHART_KEPT_MS,
      ...evaluation,
      ...readOnce,
    })),
  });

  const mayBeOfAnother = (answer: ChartAnswer) => answer.version > answer.askedVersion;

  const needsReading = (card: ChartCard, result: UseQueryResult<ChartAnswer>): boolean => {
    const { data, isError, errorUpdatedAt, dataUpdatedAt } = result;
    const since = Math.max(refreshedAt, retried[card.id]?.at ?? 0);
    if (isError) return errorUpdatedAt < Math.max(openedAt, since);
    if (!data) return true;
    if (mayBeOfAnother(data)) return layoutVersion >= data.version;
    const oldest = data.value.state === "failed" ? openedAt : openedAt - CHART_KEPT_MS;
    return dataUpdatedAt < Math.max(oldest, since);
  };

  const waiting = cards.filter((card, index) => near.has(card.id) && needsReading(card, results[index]));
  const isReading = (card: ChartCard) => asked.some((one) => one.id === card.id);

  const leaveQueue = useEffectEvent((id: string, error: Error | null) => {
    running.current.delete(id);
    setAsked((current) => current.filter((one) => one.id !== id));
    if (isApiError(error) && error.status === 404) onGone();
  });

  useEffect(() => {
    const next = waiting
      .filter((card) => !running.current.has(card.id) && results[cards.indexOf(card)].fetchStatus === "idle")
      .sort((one, other) => distance(one.id) - distance(other.id))
      .at(0);
    const [first] = asked;
    const canAsk =
      running.current.size === 0 || (running.current.size === 1 && first?.slow === true && !numbersRunning);
    if (!next || !canAsk) return;
    const { id } = next;
    running.current.add(id);
    setAsked((current) => [...current, { id, slow: false }]);
    const timer = setTimeout(
      () => setAsked((current) => current.map((one) => (one.id === id ? { ...one, slow: true } : one))),
      SLOW_CHART_MS,
    );
    void results[cards.indexOf(next)].refetch().then(({ error }) => {
      clearTimeout(timer);
      leaveQueue(id, error);
    });
  }, [waiting, asked, numbersRunning, results, cards, distance]);

  const problemOf = (error: Error | null): ChartProblem | null =>
    error ? (isBusy(error) ? "busy" : "failed") : null;

  const newest = Math.max(0, ...results.map(({ data }) => data?.version ?? 0));
  const answers = cards.flatMap((card, index) => {
    const { data } = results[index];
    return data && near.has(card.id) ? [data.evaluatedAt] : [];
  });

  return {
    watch,
    newestVersion: newest,
    oldestAt: answers.sort().at(0) ?? null,
    pending: waiting.length > 0 || cards.some((card) => near.has(card.id) && isReading(card)),
    refresh: () => setRefreshedAt(Date.now()),
    retry(cardId: string) {
      const problem = problemOf(results[cards.findIndex((card) => card.id === cardId)].error);
      setRetried((current) => ({ ...current, [cardId]: { at: Date.now(), problem } }));
    },
    viewOf(cardId: string): ChartView {
      const index = cards.findIndex((card) => card.id === cardId);
      const { data, error } = results[index];
      const isStale = data !== undefined && (mayBeOfAnother(data) || data.version > layoutVersion);
      const reading = isReading(cards[index]) || waiting.includes(cards[index]);
      return {
        answer: isStale ? undefined : data,
        problem: problemOf(error) ?? (reading && !data ? (retried[cardId]?.problem ?? null) : null),
        error,
        reading,
      };
    },
  };
}

export type Charts = ReturnType<typeof useCharts>;

export function useChartPreview(ready: ChartCard["ready"] | null, layoutVersion: number) {
  const companyId = useCompanyId();
  return useQuery({
    queryKey: dashboardKeys.chartPreview(companyId, ready),
    queryFn: ({ signal }) =>
      readChart(
        companyId,
        {
          card: {
            id: PREVIEW_CARD_ID,
            kind: "chart",
            title: PREVIEW_TITLE,
            width: 2,
            ready: ready as ChartCard["ready"],
          },
        },
        layoutVersion,
        signal,
      ),
    enabled: ready !== null,
    staleTime: 0,
    gcTime: 0,
    placeholderData: keepPreviousData,
    ...evaluation,
    ...readOnce,
  });
}
