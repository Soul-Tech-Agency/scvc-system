"use client";

import { memo, useRef, type ReactNode } from "react";

import { ActionsMenu } from "@/components/shared/actions-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { cn } from "@/lib/utils";

import { useRetryCard } from "../api/dashboard";
import type { ChartValue } from "../api/chart-types";
import type { Card, CardValue, Catalog, DashboardValues, LayoutCard } from "../api/types";
import type { CardInPlace } from "../lib/grid/placed-cards";
import { chartNames } from "../lib/chart-requests";
import { isKnownChartCard, isKnownHistory } from "../lib/known-chart";
import type { AskedValue } from "../lib/use-draft-values";
import { useGlide } from "../lib/use-glide";
import { useSameList } from "../lib/use-same-list";
import { useStableActions, type Run } from "../lib/use-stable-actions";
import { cardName, cardTitle, isKnownCard } from "../lib/known-card";
import { editCardPath } from "../lib/paths";
import { CARD_MENU, PANEL } from "../lib/texts";
import type { ChartRead } from "../lib/use-chart-queue";
import { CardSlot, SlotMenu } from "./card-frame";
import { ChartCard } from "./chart-card";
import { DashboardCard } from "./dashboard-card";
import { UnsupportedCard } from "./unsupported-card";

const GRID = "relative grid grid-cols-1 gap-4 sm:grid-cols-2 lg:auto-rows-[5rem] lg:grid-cols-12";
const GRID_LINES = cn(
  "isolate [overflow-anchor:none] *:scroll-my-20 lg:select-none lg:[&>section]:cursor-grab",
  "lg:before:absolute lg:before:-inset-3 lg:before:-z-10 lg:before:p-1 lg:motion-safe:before:animate-in lg:before:fade-in-0",
  "lg:before:bg-[radial-gradient(circle,var(--input)_1px,transparent_2px)] lg:before:bg-origin-content lg:before:bg-size-[calc(100%/12)_6rem] lg:before:bg-position-[calc(-100%/22)_-3rem]",
  "[&>section>*]:transition-[scale,box-shadow] [&>section>*]:duration-200 [&>section>*]:ease-app motion-reduce:[&>section>*]:transition-none",
  "[&>section[data-dragged]>*]:shadow-md motion-safe:[&>section[data-dragged]>*]:scale-[1.02]",
);
const LAYERS = "[&>section]:will-change-[translate,transform]";
const SKELETON_CARDS = 3;
const MENU = <SlotMenu />;

export function DashboardGridSkeleton() {
  return (
    <div role="status" aria-label={PANEL.loading} className={GRID}>
      {Array.from({ length: SKELETON_CARDS }, (_, index) => (
        <div
          key={index}
          className="flex min-h-36 flex-col gap-4 surface p-4 lg:col-span-4 lg:row-span-2"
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

function NumberCell({
  card,
  cards,
  w,
  h,
  value,
  catalog,
  loading,
  dimmed,
  isEditing,
  canRetry,
  isIncomplete,
  isRead,
  answer,
  problem,
  staleSince,
  retrying,
  canRetryRead,
  on,
}: Omit<CellProps, "card"> & { card: Card }) {
  const retry = useRetryCard();
  const retryCard = () =>
    retry.mutate(card.id, {
      onError: (error) => {
        if (isApiError(error) && error.status === 404) on("gone");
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
      canEdit={!isEditing}
      isIncomplete={isIncomplete}
      onRetry={canRetry ? (isEditing ? () => on("retryValue", card.id) : retryCard) : undefined}
      retrying={retry.isPending}
      place={{ w, h }}
      history={
        isRead
          ? {
              answer: answer && isKnownHistory(answer) ? answer : undefined,
              failed: problem !== null || (answer !== undefined && !isKnownHistory(answer)),
              staleSince,
              retrying,
              onRetry: canRetryRead ? () => on("retryRead", card.id) : undefined,
            }
          : undefined
      }
      menu={MENU}
    />
  );
}

type CellProps = {
  card: LayoutCard;
  cards: readonly LayoutCard[];
  w: number;
  h: number;
  value: CardValue | undefined;
  catalog: Catalog | undefined;
  loading: boolean;
  dimmed: boolean;
  isEditing: boolean;
  canRetry: boolean;
  isIncomplete: boolean | undefined;
  isRead: boolean;
  answer: ChartValue | undefined;
  problem: ChartRead["problem"];
  staleSince: string | null;
  retrying: boolean;
  canRetryRead: boolean;
  on: Run<{ gone: () => void; retryValue: (cardId: string) => void; retryRead: (cardId: string) => void }>;
};

const GridCell = memo(function GridCell(props: CellProps) {
  const { card, cards, w, h, catalog, isEditing, answer, problem, dimmed, staleSince, retrying, canRetryRead, on } = props;
  if (isKnownChartCard(card)) {
    return (
      <ChartCard
        card={card}
        place={{ w, h }}
        names={chartNames(card, catalog)}
        canEdit={!isEditing}
        value={answer}
        problem={problem}
        dimmed={dimmed}
        staleSince={staleSince}
        retrying={retrying}
        onRetry={canRetryRead ? () => on("retryRead", card.id) : undefined}
        menu={MENU}
      />
    );
  }
  if (!isKnownCard(card)) return <UnsupportedCard card={card} title={cardTitle(card, cards)} place={{ w, h }} menu={MENU} />;
  return <NumberCell {...props} card={card} />;
});

export function DashboardGrid({
  placed,
  values,
  catalog,
  fetching,
  failed,
  chartOf,
  controls,
  asked,
  isMoving = false,
  onGone,
  onRemove,
  children,
}: {
  placed: readonly CardInPlace[];
  values: DashboardValues | undefined;
  catalog: Catalog | undefined;
  fetching: boolean;
  failed: boolean;
  chartOf: (cardId: string) => ChartRead | undefined;
  controls?: (card: CardInPlace) => ReactNode;
  asked?: ReadonlyMap<string, AskedValue>;
  isMoving?: boolean;
  onGone?: () => void;
  onRemove?: (card: LayoutCard) => void;
  children?: ReactNode;
}) {
  const cards = useSameList(placed.map(({ card }) => card));
  const grid = useRef<HTMLDivElement>(null);
  useGlide(grid, placed.map(({ id, x, y }) => `${id} ${x} ${y}`).join());
  const on = useStableActions({
    gone: () => onGone?.(),
    retryValue: (cardId: string) => asked?.get(cardId)?.retry?.(),
    retryRead: (cardId: string) => chartOf(cardId)?.onRetry?.(),
  });
  const menuOf = (item: CardInPlace) => {
    const { card } = item;
    if (controls) return controls(item);
    const remove = () => onRemove?.(card);
    if (isKnownChartCard(card) || isKnownCard(card)) return <EditableCardMenu card={card} onRemove={remove} />;
    return (
      <ActionsMenu
        label={CARD_MENU.name(cardName(card, cards))}
        entries={[{ kind: "destructive", label: CARD_MENU.remove, onSelect: remove }]}
      />
    );
  };
  return (
    <div
      ref={grid}
      className={cn(GRID, controls && GRID_LINES, isMoving && LAYERS)}
      data-grid=""
      aria-busy={fetching || undefined}
    >
      {placed.map((item) => {
        const { card, x, y, w, h } = item;
        const read = chartOf(card.id);
        const own = asked?.get(card.id);
        const value = own ? (own.value ?? undefined) : values?.cards.find(({ id }) => id === card.id);
        const isDimmed = !isKnownChartCard(card) && !own && fetching && value !== undefined;
        return (
          <CardSlot key={card.id} value={{ place: { x, y, w, h }, menu: menuOf(item) }}>
            <GridCell
              card={card}
              cards={cards}
              w={w}
              h={h}
              value={value}
              catalog={catalog}
              loading={own ? own.loading : fetching && !value}
              dimmed={isDimmed || read?.dimmed === true}
              isEditing={controls !== undefined}
              canRetry={controls ? own?.retry !== undefined : !failed}
              isIncomplete={own?.isIncomplete}
              isRead={read !== undefined}
              answer={read?.value}
              problem={read?.problem ?? null}
              staleSince={read?.staleSince ?? null}
              retrying={read?.retrying ?? false}
              canRetryRead={read?.onRetry !== undefined}
              on={on}
            />
          </CardSlot>
        );
      })}
      {children}
    </div>
  );
}
