"use client";

import { useMemo } from "react";

import { ActionsMenu } from "@/components/shared/actions-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { cn } from "@/lib/utils";

import type { Charts } from "../api/charts";
import { useRetryCard } from "../api/dashboard";
import type {
  Card,
  CardValue,
  CardWidth,
  Catalog,
  ChartCard as ChartCardData,
  DashboardValues,
  LayoutCard,
} from "../api/types";
import { isChartCard } from "../lib/charts";
import { cardName, cardTitle, isKnownCard } from "../lib/known-card";
import { editCardPath } from "../lib/paths";
import { shownWidths } from "../lib/spans";
import { CARD_MENU, PANEL } from "../lib/texts";
import { ChartCard } from "./chart-card";
import { DashboardCard } from "./dashboard-card";
import { UnsupportedCard } from "./unsupported-card";

const GRID = "grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3";
const SPANS: Record<CardWidth, string | undefined> = {
  1: "",
  2: "sm:col-span-2",
  3: "sm:col-span-2 lg:col-span-3",
};
const SKELETON_CARDS = 3;

function CardMenu({ card, onRemove }: { card: Card | ChartCardData; onRemove: () => void }) {
  return (
    <ActionsMenu
      label={CARD_MENU.name(card.title)}
      entries={[
        { kind: "link", label: CARD_MENU.edit, href: editCardPath(card.id) },
        { kind: "destructive", label: CARD_MENU.remove, onSelect: onRemove },
      ]}
    />
  );
}

export function DashboardGridSkeleton() {
  return (
    <div role="status" aria-label={PANEL.loading} className={GRID}>
      {Array.from({ length: SKELETON_CARDS }, (_, index) => (
        <div key={index} className="flex flex-col gap-4 rounded-xl border bg-card p-4">
          <Skeleton className="h-5 w-32 motion-reduce:animate-none" />
          <Skeleton className="h-9 w-40 max-w-full motion-reduce:animate-none" />
        </div>
      ))}
    </div>
  );
}

function GridCard({
  card,
  value,
  catalog,
  loading,
  dimmed,
  canRetry,
  onGone,
  onRemove,
}: {
  card: Card;
  value: CardValue | undefined;
  catalog: Catalog | undefined;
  loading: boolean;
  dimmed: boolean;
  canRetry: boolean;
  onGone: () => void;
  onRemove: () => void;
}) {
  const retry = useRetryCard();
  const retryCard = () =>
    retry.mutate(card.id, {
      onError: (error) => {
        if (isApiError(error) && error.status === 404) onGone();
        else if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
      },
    });
  return (
    <DashboardCard
      card={card}
      value={value}
      catalog={catalog}
      loading={loading}
      dimmed={dimmed}
      canEdit
      onRetry={canRetry ? retryCard : undefined}
      retrying={retry.isPending}
      className={SPANS[card.width]}
      menu={<CardMenu card={card} onRemove={onRemove} />}
    />
  );
}

function GridChart({
  card,
  width,
  charts,
  catalog,
  naming,
  onRemove,
}: {
  card: ChartCardData;
  width: CardWidth;
  charts: Charts;
  catalog: Catalog | undefined;
  naming: boolean;
  onRemove: () => void;
}) {
  const { watch } = charts;
  const ref = useMemo(() => watch(card.id), [watch, card.id]);
  const { answer, problem, reading } = charts.viewOf(card.id);
  const failed = problem !== null || answer?.value.state === "failed";
  return (
    <ChartCard
      ref={ref}
      card={card}
      value={naming && card.ready.options.category_id ? undefined : answer?.value}
      problem={problem}
      catalog={catalog}
      dimmed={reading && answer !== undefined && !failed}
      canEdit
      onRetry={() => charts.retry(card.id)}
      retrying={reading && failed}
      className={SPANS[width]}
      menu={<CardMenu card={card} onRemove={onRemove} />}
    />
  );
}

export function DashboardGrid({
  cards,
  charts,
  values,
  catalog,
  naming,
  fetching,
  failed,
  onGone,
  onRemove,
}: {
  cards: readonly LayoutCard[];
  charts: Charts;
  values: DashboardValues | undefined;
  catalog: Catalog | undefined;
  naming: boolean;
  fetching: boolean;
  failed: boolean;
  onGone: () => void;
  onRemove: (card: LayoutCard) => void;
}) {
  const widths = shownWidths(cards);
  const hasChart = cards.some(isChartCard);
  return (
    <div className={cn(GRID, hasChart && "items-start")} aria-busy={fetching || undefined}>
      {cards.map((card, index) => {
        if (isChartCard(card)) {
          return (
            <GridChart
              key={card.id}
              card={card}
              width={widths[index]}
              charts={charts}
              catalog={catalog}
              naming={naming}
              onRemove={() => onRemove(card)}
            />
          );
        }
        if (!isKnownCard(card)) {
          return (
            <UnsupportedCard
              key={card.id}
              card={card}
              title={cardTitle(card, cards)}
              className={SPANS[card.width ?? 1]}
              menu={
                <ActionsMenu
                  label={CARD_MENU.name(cardName(card, cards))}
                  entries={[{ kind: "destructive", label: CARD_MENU.remove, onSelect: () => onRemove(card) }]}
                />
              }
            />
          );
        }
        const value = values?.cards.find((item) => item.id === card.id);
        return (
          <GridCard
            key={card.id}
            card={card}
            value={value}
            catalog={catalog}
            loading={fetching && !value}
            dimmed={fetching && value !== undefined}
            canRetry={!failed}
            onGone={onGone}
            onRemove={() => onRemove(card)}
          />
        );
      })}
    </div>
  );
}
