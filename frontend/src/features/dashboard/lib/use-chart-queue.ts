import { useEffect, useEffectEvent, useState } from "react";

import { errorMessage, isApiError } from "@/lib/api/api-error";

import type { ChartValue } from "../api/chart-types";
import { isBusy, useChartQueries, type ChartRequest } from "../api/dashboard";
import type { DashboardValues } from "../api/types";
import { CHOICE_FIELDS } from "./chart-choice";
import { cardTitleId } from "./focus-card";

const SLOW_MS = 3_000;
const ONE_ROW_AHEAD = "272px 0px";

type Problem = "failed" | "busy";
type Asked = { at: number; round: number; reading?: string; retried?: Problem };

export type ChartRefusal = { name: string; message: string };
export type ChartRead = {
  value?: ChartValue;
  problem: Problem | null;
  dimmed: boolean;
  staleSince: string | null;
  retrying: boolean;
  onRetry?: () => void;
  isPreview: boolean;
  refusal: ChartRefusal | null;
};

function refusalOf(error: unknown): ChartRefusal | null {
  if (!isApiError(error) || error.status !== 422) return null;
  return { name: CHOICE_FIELDS[error.field?.split("/").at(-1) ?? ""] ?? "choice.chart", message: errorMessage(error) };
}

function sectionOf(cardId: string): Element | null {
  return document.getElementById(cardTitleId(cardId))?.closest("section") ?? null;
}

function distanceToView(cardId: string): number {
  const box = sectionOf(cardId)?.getBoundingClientRect();
  if (!box) return Infinity;
  return Math.max(0, -box.bottom, box.top - window.innerHeight);
}

function useNearCards(cardIds: readonly string[], drawnIn: string): ReadonlySet<string> {
  const [near, setNear] = useState<ReadonlySet<string>>(new Set());
  const watched = cardIds.join();
  useEffect(() => {
    if (!watched) return;
    const cardOf = new Map<Element, string>();
    for (const cardId of watched.split(",")) {
      const section = sectionOf(cardId);
      if (section) cardOf.set(section, cardId);
    }
    const observer = new IntersectionObserver(
      (entries) =>
        setNear((current) => {
          const next = new Set(current);
          for (const { target, isIntersecting } of entries) {
            const cardId = cardOf.get(target);
            if (cardId && isIntersecting) next.add(cardId);
            else if (cardId) next.delete(cardId);
          }
          return next;
        }),
      { rootMargin: ONE_ROW_AHEAD },
    );
    for (const section of cardOf.keys()) observer.observe(section);
    return () => observer.disconnect();
  }, [watched, drawnIn]);
  return near;
}

export function useChartQueue(
  requests: readonly ChartRequest[],
  {
    values,
    isReadingValues,
    layoutVersion,
    drawnIn,
    onGone,
  }: { values: DashboardValues | undefined; isReadingValues: boolean; layoutVersion: number; drawnIn: string; onGone: () => void },
) {
  const queries = useChartQueries(requests, layoutVersion);
  const near = useNearCards(requests.map(({ cardId }) => cardId), drawnIn);
  const [round, setRound] = useState(0);
  const [asked, setAsked] = useState<Readonly<Record<string, Asked>>>({});
  const reading = values?.evaluated_at;

  const charts = requests.map((request, index) => {
    const query = queries[index];
    const last = asked[request.key];
    const isRunning = query.fetchStatus !== "idle";
    const today = values?.cards.find((card) => card.id === request.cardId)?.value;
    const answeredAt = Math.max(query.dataUpdatedAt, query.errorUpdatedAt);
    const isOvertaken = query.isSuccess && query.data.isAhead && query.data.meta.version <= layoutVersion;
    const isAnswered = last?.round === round && (isRunning || (answeredAt >= last.at && !isOvertaken));
    const isAnotherToday =
      request.isHistory && isAnswered && query.data?.data.state === "ok" && query.data.data.value !== today;
    const canAsk = !isRunning && !(request.isHistory && isReadingValues);
    return {
      ...request,
      query,
      last,
      isRunning,
      isAnswered,
      isAnotherToday,
      isWaiting: canAsk && (!isAnswered || (isAnotherToday && last.reading !== reading)),
    };
  });

  const ask = useEffectEvent((key: string) => {
    const chart = charts.find((item) => item.key === key);
    if (!chart) return;
    const next: Asked = { ...(chart.last?.round === round ? chart.last : {}), at: Date.now(), round };
    if (chart.isAnotherToday) next.reading = reading;
    setAsked((current) => ({ ...current, [key]: next }));
    void chart.query.refetch();
  });

  const running = charts.filter(({ isRunning }) => isRunning);
  const waiting = charts.filter(({ isWaiting, cardId, preview }) => isWaiting && (preview || near.has(cardId)));
  const waitingKeys = waiting.map(({ key }) => key).join();
  const hasPreview = waiting.some(({ preview }) => preview);
  const isFull = running.length >= (isReadingValues ? 1 : 2);
  const freeAt = running.length > 0 && !hasPreview ? (running[0].last?.at ?? 0) + SLOW_MS : 0;
  const askNearest = useEffectEvent(() => {
    const [nearest] = waiting
      .map(({ key, cardId, preview }) => ({ key, distance: preview ? -1 : distanceToView(cardId) }))
      .sort((one, other) => one.distance - other.distance);
    if (nearest && nearest.distance < Infinity) ask(nearest.key);
  });
  useEffect(() => {
    if (!waitingKeys || isFull) return;
    const timer = setTimeout(() => askNearest(), Math.max(0, freeAt - Date.now()));
    return () => clearTimeout(timer);
  }, [waitingKeys, isFull, freeAt, near]);

  const goneIds = charts
    .filter(({ query, preview }) => !preview && isApiError(query.error) && query.error.status === 404)
    .map(({ cardId }) => cardId)
    .join();
  const reportGone = useEffectEvent(onGone);
  useEffect(() => {
    if (goneIds) reportGone();
  }, [goneIds]);

  const readOf = (cardId: string): ChartRead | undefined => {
    const chart = charts.find((item) => item.cardId === cardId);
    if (!chart) return undefined;
    const { key, query, last, isRunning, isAnswered, preview } = chart;
    const answer = query.data?.isAhead ? undefined : query.data;
    const retrying = last?.retried !== undefined && (isRunning || (last.round === round && !isAnswered));
    const dimmed = answer !== undefined && (!isAnswered || isRunning);
    const error: Problem | null = query.isError ? (isBusy(query.error) ? "busy" : "failed") : null;
    const problem = retrying && !answer ? (last.retried ?? null) : error;
    return {
      isPreview: preview !== undefined,
      refusal: refusalOf(query.error),
      value: answer?.data,
      problem,
      dimmed,
      staleSince: dimmed ? answer.meta.evaluated_at : null,
      retrying,
      onRetry: () => {
        if (isRunning) return;
        setAsked((current) => ({ ...current, [key]: { at: Date.now(), round, reading, retried: error ?? "failed" } }));
      },
    };
  };

  return {
    readOf,
    isBehind: charts.some(({ query }) => query.data?.isAhead && query.data.meta.version > layoutVersion),
    evaluatedAt: charts
      .filter(({ query, isAnswered, isRunning }) => isAnswered && !isRunning && query.isSuccess)
      .map(({ query }) => query.data?.meta.evaluated_at ?? "")
      .filter(Boolean),
    askAgain: () => setRound((current) => current + 1),
  };
}
