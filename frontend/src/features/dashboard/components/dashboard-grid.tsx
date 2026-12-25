"use client";

import type { ReactNode } from "react";

import { ActionsMenu } from "@/components/shared/actions-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { cn } from "@/lib/utils";

import { useRetryCard } from "../api/dashboard";
import type { Card, CardValue, Catalog, DashboardValues, LayoutCard } from "../api/types";
import type { Place } from "../lib/grid/geometry";
import type { CardInPlace } from "../lib/grid/placed-cards";
import type { AskedValue } from "../lib/use-draft-values";
import { cardName, cardTitle, isKnownCard } from "../lib/known-card";
import { editCardPath } from "../lib/paths";
import { CARD_MENU, PANEL } from "../lib/texts";
import { DashboardCard } from "./dashboard-card";
import { UnsupportedCard } from "./unsupported-card";

const GRID = "grid grid-cols-1 gap-4 sm:grid-cols-2 lg:auto-rows-[5rem] lg:grid-cols-12";
const GRID_LINES =
  "[overflow-anchor:none] *:scroll-my-20 lg:select-none lg:[&>section]:cursor-grab lg:bg-[linear-gradient(to_right,transparent_calc(100%-1rem),var(--background)_0),linear-gradient(var(--muted)_5rem,transparent_0)] lg:bg-size-[calc((100%+1rem)/12)_6rem]";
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

function GridCard({
  card,
  cards,
  place,
  value,
  catalog,
  loading,
  dimmed,
  canRetry,
  isIncomplete,
  onRetryAsked,
  controls,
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
  isIncomplete?: boolean;
  onRetryAsked?: () => void;
  controls?: ReactNode;
  onGone?: () => void;
  onRemove?: () => void;
}) {
  const retry = useRetryCard();
  const retryCard = () =>
    retry.mutate(card.id, {
      onError: (error) => {
        if (isApiError(error) && error.status === 404) onGone?.();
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
      dimmed={dimmed}
      canEdit={!controls}
      isIncomplete={isIncomplete}
      onRetry={controls ? onRetryAsked : canRetry ? retryCard : undefined}
      retrying={retry.isPending}
      place={place}
      menu={
        controls ?? (
          <ActionsMenu
            label={CARD_MENU.name(card.title)}
            entries={[
              { kind: "link", label: CARD_MENU.edit, href: editCardPath(card.id) },
              { kind: "destructive", label: CARD_MENU.remove, onSelect: () => onRemove?.() },
            ]}
          />
        )
      }
    />
  );
}

export function DashboardGrid({
  placed,
  values,
  catalog,
  fetching,
  failed,
  controls,
  asked,
  onGone,
  onRemove,
  children,
}: {
  placed: readonly CardInPlace[];
  values: DashboardValues | undefined;
  catalog: Catalog | undefined;
  fetching: boolean;
  failed: boolean;
  controls?: (card: CardInPlace) => ReactNode;
  asked?: ReadonlyMap<string, AskedValue>;
  onGone?: () => void;
  onRemove?: (card: LayoutCard) => void;
  children?: ReactNode;
}) {
  const cards = placed.map(({ card }) => card);
  return (
    <div className={cn(GRID, controls && GRID_LINES)} data-grid="" aria-busy={fetching || undefined}>
      {placed.map(({ card, ...place }) => {
        if (!isKnownCard(card)) {
          return (
            <UnsupportedCard
              key={card.id}
              card={card}
              title={cardTitle(card, cards)}
              place={place}
              menu={
                controls?.({ card, ...place }) ?? (
                  <ActionsMenu
                    label={CARD_MENU.name(cardName(card, cards))}
                    entries={[{ kind: "destructive", label: CARD_MENU.remove, onSelect: () => onRemove?.(card) }]}
                  />
                )
              }
            />
          );
        }
        const own = asked?.get(card.id);
        const value = own ? (own.value ?? undefined) : values?.cards.find((item) => item.id === card.id);
        return (
          <GridCard
            key={card.id}
            card={card}
            cards={cards}
            place={place}
            value={value}
            catalog={catalog}
            loading={own ? own.loading : fetching && !value}
            dimmed={!own && fetching && value !== undefined}
            isIncomplete={own?.isIncomplete}
            onRetryAsked={own?.retry}
            canRetry={!failed}
            controls={controls?.({ card, ...place })}
            onGone={onGone}
            onRemove={() => onRemove?.(card)}
          />
        );
      })}
      {children}
    </div>
  );
}
