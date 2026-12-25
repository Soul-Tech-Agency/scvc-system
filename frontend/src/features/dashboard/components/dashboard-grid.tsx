"use client";

import { ActionsMenu } from "@/components/shared/actions-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useRetryCard } from "../api/dashboard";
import type { Card, CardValue, Catalog, DashboardValues, LayoutCard } from "../api/types";
import type { Place } from "../lib/grid/geometry";
import type { CardInPlace } from "../lib/grid/placed-cards";
import { chartNames } from "../lib/chart-requests";
import { isKnownChartCard, isKnownHistory } from "../lib/known-chart";
import { cardName, cardTitle, isKnownCard } from "../lib/known-card";
import { editCardPath } from "../lib/paths";
import { CARD_MENU, PANEL } from "../lib/texts";
import type { ChartRead } from "../lib/use-chart-queue";
import { ChartCard } from "./chart-card";
import { DashboardCard } from "./dashboard-card";
import { UnsupportedCard } from "./unsupported-card";

const GRID = "grid grid-cols-1 gap-4 sm:grid-cols-2 lg:auto-rows-[5rem] lg:grid-cols-12";
const SKELETON_CARDS = 3;

export function DashboardGridSkeleton() {
  return (
    <div role="status" aria-label={PANEL.loading} className={GRID}>
      {Array.from({ length: SKELETON_CARDS }, (_, index) => (
        <div
          key={index}
          className="flex min-h-36 flex-col gap-4 rounded-xl border bg-card p-4 lg:col-span-4 lg:row-span-2"
        >
          <Skeleton className="h-5 w-32 motion-reduce:animate-none" />
          <Skeleton className="h-9 w-40 max-w-full motion-reduce:animate-none" />
        </div>
      ))}
    </div>
  );
}

function EditableCardMenu({ card, onRemove }: { card: Pick<Card, "id" | "title">; onRemove: () => void }) {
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

function GridCard({
  card,
  cards,
  place,
  value,
  catalog,
  loading,
  dimmed,
  canRetry,
  history,
  onGone,
  onRemove,
}: {
  card: Card;
  cards: readonly LayoutCard[];
  place: Place;
  value: CardValue | undefined;
  catalog: Catalog | undefined;
  loading: boolean;
  dimmed: boolean;
  canRetry: boolean;
  history: ChartRead | undefined;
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
      cards={cards}
      loading={loading}
      dimmed={dimmed || history?.dimmed === true}
      canEdit
      onRetry={canRetry ? retryCard : undefined}
      retrying={retry.isPending}
      place={place}
      history={
        history && {
          answer: history.value && isKnownHistory(history.value) ? history.value : undefined,
          failed: history.problem !== null || (history.value !== undefined && !isKnownHistory(history.value)),
          staleSince: history.staleSince,
          retrying: history.retrying,
          onRetry: history.onRetry,
        }
      }
      menu={<EditableCardMenu card={card} onRemove={onRemove} />}
    />
  );
}

export function DashboardGrid({
  placed,
  values,
  catalog,
  fetching,
  failed,
  chartOf,
  onGone,
  onRemove,
}: {
  placed: readonly CardInPlace[];
  values: DashboardValues | undefined;
  catalog: Catalog | undefined;
  fetching: boolean;
  failed: boolean;
  chartOf: (cardId: string) => ChartRead | undefined;
  onGone: () => void;
  onRemove: (card: LayoutCard) => void;
}) {
  const cards = placed.map(({ card }) => card);
  return (
    <div className={GRID} aria-busy={fetching || undefined}>
      {placed.map(({ card, ...place }) => {
        const read = chartOf(card.id);
        if (isKnownChartCard(card)) {
          return (
            <ChartCard
              key={card.id}
              card={card}
              place={place}
              names={chartNames(card, catalog)}
              canEdit
              {...read}
              menu={<EditableCardMenu card={card} onRemove={() => onRemove(card)} />}
            />
          );
        }
        if (!isKnownCard(card)) {
          return (
            <UnsupportedCard
              key={card.id}
              card={card}
              title={cardTitle(card, cards)}
              place={place}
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
            cards={cards}
            place={place}
            value={value}
            catalog={catalog}
            loading={fetching && !value}
            dimmed={fetching && value !== undefined}
            canRetry={!failed}
            history={read}
            onGone={onGone}
            onRemove={() => onRemove(card)}
          />
        );
      })}
    </div>
  );
}
