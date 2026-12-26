"use client";

import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  ChevronDown,
  ChevronUp,
  CircleAlert,
  GripVertical,
  MoreHorizontal,
  Plus,
  Undo2,
} from "lucide-react";
import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Popover, PopoverAnchor, PopoverContent, PopoverTrigger } from "@/components/ui/popover";

import { useCatalog } from "../api/dashboard";
import type { ChartCard } from "../api/chart-types";
import type { Card, CardValue, Catalog, DashboardValues, LayoutCard, LayoutInput } from "../api/types";
import { chartModel, chartModelSizes } from "../lib/chart-model";
import { cardTitleId } from "../lib/focus-card";
import { chartProblem, filterProblem, galleryGroups, titleProblem } from "../lib/gallery";
import { COLUMNS, readingOrder, resizeStep, type Direction, type PlacedCard, type Size } from "../lib/grid/geometry";
import { cardsInPlace, firstSize, inPhoneOrder, kindOf, type CardInPlace } from "../lib/grid/placed-cards";
import { cardsOf, changeDraft, isSameCards, isSamePlaces, placesOf, useDraft } from "../lib/grid/use-draft";
import { cardName, isKnownCard } from "../lib/known-card";
import { isEditableCard, isKnownChartCard, isSameChart } from "../lib/known-chart";
import { MAX_CARDS } from "../lib/limits";
import { scrollToCard } from "../lib/motion";
import { hasPastValues, numberModel, numberModelSizes, readsOnlyPastFigures } from "../lib/number-model";
import { cardsUsing } from "../lib/references";
import { CARD_MENU, CATALOG_FAILED, EDIT_GRID, EDITOR, MODELS, ORDER, PANEL, REMOVE, SIZES } from "../lib/texts";
import type { ChartRead } from "../lib/use-chart-queue";
import { useDraftValues } from "../lib/use-draft-values";
import { useLeaveGuard } from "../lib/use-leave-guard";
import { focusElement, useNextFocus } from "../lib/use-next-focus";
import { useReadable } from "../lib/use-readable";
import { useWideGrid } from "../lib/use-wide-grid";
import { placeStyle } from "./card-frame";
import { CardPanel } from "./card-panel";
import { DashboardGrid } from "./dashboard-grid";
import { Gallery } from "./gallery";
import { RemoveCardDialog } from "./remove-card-dialog";
import { useDrag } from "./use-drag";

const ARROWS = [
  { direction: "left", Icon: ArrowLeft },
  { direction: "up", Icon: ArrowUp },
  { direction: "down", Icon: ArrowDown },
  { direction: "right", Icon: ArrowRight },
] as const;
const ORDER_BUTTONS = [
  { direction: "up", Icon: ChevronUp },
  { direction: "down", Icon: ChevronDown },
] as const;
type Removal = { card: LayoutCard; cards: readonly LayoutCard[]; open: boolean; focusId: string | null; askedFrom: string };
const SIZE_STEPS = ["left", "right", "up", "down"] as const;
const KEYS: Partial<Record<string, Direction>> = {
  ArrowLeft: "left",
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowRight: "right",
};
const SIZE_COLUMNS = COLUMNS / SIZES.length;

export const SAVE_EDIT_ID = "salvar-dashboard";
const ADD_ID = "adicionar-elemento";
const ASIDE_ID = "painel-de-edicao";

function handleId(cardId: string): string {
  return `card-${cardId}-mover`;
}

function menuId(cardId: string): string {
  return `card-${cardId}-acoes`;
}

function detailsOf({ kind }: Card | ChartCard): string {
  return kind === "chart" ? EDIT_GRID.chartDetails : EDIT_GRID.details;
}

export function EditGrid({
  cards,
  values,
  readOf,
  onDraftChange,
  catalog,
  fetching,
  failed,
  saving,
  refills,
  error,
  onSave,
  onLeave,
}: {
  cards: readonly LayoutCard[];
  values: DashboardValues | undefined;
  readOf: (cardId: string) => ChartRead | undefined;
  onDraftChange: (drafted: readonly CardInPlace[]) => void;
  catalog: Catalog | undefined;
  fetching: boolean;
  failed: boolean;
  saving: boolean;
  refills: boolean;
  error: { message: string; canRetry: boolean } | null;
  onSave: (cards: LayoutInput["cards"], values: ReadonlyMap<string, CardValue | null>) => void;
  onLeave: () => void;
}) {
  const [start] = useState(() => cardsInPlace(cards));
  const [stored] = useState(() => start.map(({ card }) => card));
  const [draft, change] = useDraft(
    start.map(({ id, x, y, w, h }) => ({ id, x, y, w, h })),
    stored,
  );
  const ordered = cardsOf(draft);
  const [hasGallery, setHasGallery] = useState(false);
  const [openedId, setOpenedId] = useState<string | null>(null);
  const [isChecked, setIsChecked] = useState(false);
  const [addedId, setAddedId] = useState<string | null>(null);
  const [removing, setRemoving] = useState<Removal | null>(null);
  const movesFocus = useRef(false);
  const leftModels = useRef<Record<string, Partial<Record<string, Pick<ChartCard, "model">>>>>({});
  const isWide = useWideGrid();
  const findCard = (cardId: string | null) =>
    document.getElementById(isWide ? handleId(cardId ?? "") : menuId(cardId ?? "")) ?? document.getElementById(ADD_ID);
  const [panel, setPanel] = useState<string | null>(null);
  const [announced, setAnnounced] = useState<{ id: string; name: string } | null>(null);
  const [confirming, setConfirming] = useState(false);
  const anchor = useRef({ getBoundingClientRect: () => new DOMRect() });
  const focusNext = useNextFocus();
  const helpId = useId();

  const { gesture, history } = draft;
  const places = placesOf(draft);
  const changed = !isSamePlaces(places, draft.first) || !isSameCards(ordered, stored);
  const guard = useLeaveGuard(changed);
  const cardOf = (cardId: string) => ordered.find(({ id }) => id === cardId);

  const announce = (id: string, card = cardOf(id)) => setAnnounced({ id, name: card ? cardName(card, ordered) : "" });

  const take = (id: string) => {
    change({ type: "take", id });
    announce(id);
  };

  const readable = useReadable();
  const [goneCategories, setGoneCategories] = useState<readonly string[]>([]);
  const gone = ordered
    .filter(isKnownChartCard)
    .filter(({ id }) => readOf(id)?.value?.state === "unavailable")
    .map(({ ready }) => ready.options.category_id)
    .find((category) => category && !goneCategories.includes(category));
  if (gone) setGoneCategories([...goneCategories, gone]);
  const readableFor = ({ ready }: ChartCard) => ({
    ...readable,
    categories: readable.categories || goneCategories.includes(ready.options.category_id ?? ""),
  });
  const opened = ordered.find(({ id }) => id === openedId);
  const openedCard = opened && isEditableCard(opened) ? opened : null;
  const catalogQuery = useCatalog(hasGallery || openedCard !== null || panel !== null);
  const isFull = ordered.length >= MAX_CARDS;

  const problemOf = (card: Card | ChartCard) => {
    const before = stored.find(({ id }) => id === card.id);
    if (!catalog) return null;
    const wrongTitle = before?.title === card.title ? null : titleProblem(card);
    if (isKnownChartCard(card)) {
      return wrongTitle ?? (before && isSameChart(before, card) ? null : chartProblem(card, catalog, readableFor(card)));
    }
    const isSameFormula = before && isKnownCard(before) && before.formula === card.formula;
    return wrongTitle ?? (isSameFormula ? null : filterProblem(card, catalog, readable));
  };
  const asked = useDraftValues(stored, ordered, (card) => !catalog || filterProblem(card, catalog, readable) === null);
  const firstProblem = isChecked
    ? ordered.filter(isEditableCard).map(problemOf).find((problem) => problem !== null)
    : undefined;

  const focusPanel = () =>
    focusNext(() => {
      const aside = document.getElementById(ASIDE_ID);
      return aside?.querySelector<HTMLElement>('[aria-invalid="true"]') ?? aside?.querySelector<HTMLElement>("input");
    });

  const openPanel = (cardId: string) => {
    setOpenedId(cardId);
    focusPanel();
  };

  const closePanel = (cardId: string) => {
    setOpenedId(null);
    if (hasGallery) focusPanel();
    else focusNext(() => findCard(cardId));
  };

  const closeGallery = () => {
    setHasGallery(false);
    focusNext(() => document.getElementById(ADD_ID));
  };

  const settleNew = (card: LayoutCard) => {
    setIsChecked(false);
    announce(card.id, card);
    setAddedId(card.id);
    if (isKnownCard(card) && catalog && filterProblem(card, catalog, readable) !== null) openPanel(card.id);
  };

  const { moving, dragProps } = useDrag({
    places,
    disabled: saving,
    newCard: (itemId) => {
      const item = catalog && galleryGroups(catalog).flatMap(({ items }) => items).find(({ id }) => id === itemId);
      if (!item || isFull) return null;
      const card = item.card(crypto.randomUUID());
      return { card, size: firstSize(card) };
    },
    onTake: (id, card) => {
      if (!card) take(id);
      else {
        change({ type: "carry", card });
        announce(id, card);
      }
    },
    onPlace: (id, to, fresh) => {
      const card = fresh ?? cardOf(id);
      if (!to) change({ type: "out" });
      else if (card) change({ type: "place", kind: kindOf(card), to });
    },
    onDrop: () => {
      change({ type: "drop" });
      if (gesture?.card && places.some(({ id }) => id === gesture.id)) settleNew(gesture.card);
    },
    onPutBack: () => change({ type: "put_back" }),
  });
  const settledPlaces = moving ? draft.dropped : places;
  const order = [
    ...readingOrder(settledPlaces),
    ...places.filter(({ id }) => !settledPlaces.some((place) => place.id === id)),
  ].map(({ id }) => id);
  const onGrid = order.flatMap((id) => {
    const [card, place] = [cardOf(id), places.find((item) => item.id === id)];
    return card && place ? [{ ...place, card }] : [];
  });
  const placed = isWide ? onGrid : inPhoneOrder(onGrid);
  const landing = moving?.mode === "move" ? places.find(({ id }) => id === moving.id) : undefined;

  const takenId = gesture?.id;
  useEffect(() => {
    if (!takenId || moving) return;
    scrollToCard(document.getElementById(cardTitleId(takenId))?.closest("section"));
  }, [takenId, places, moving]);

  useEffect(() => {
    if (!addedId) return;
    scrollToCard(document.getElementById(cardTitleId(addedId))?.closest("section"));
  }, [addedId]);

  const { dropped, cards: keptCards } = draft;
  const carried = gesture?.card;
  useLayoutEffect(() => {
    const kept = dropped.flatMap((place) => {
      const card = keptCards.find(({ id }) => id === place.id);
      return card ? [{ ...place, card }] : [];
    });
    onDraftChange(carried ? [...kept, { id: carried.id, x: 0, y: 0, ...firstSize(carried), card: carried }] : kept);
  }, [onDraftChange, dropped, keptCards, carried]);

  const announcedPlace = places.find((place) => place.id === announced?.id);
  const announcement = () => {
    if (!announced) return "";
    if (!announcedPlace) return moving ? "" : PANEL.count(ordered.length);
    if (isWide) {
      const { x, y, w, h } = announcedPlace;
      return EDIT_GRID.place(announced.name, x + 1, y + 1, w, h);
    }
    const index = placed.findIndex(({ id }) => id === announced.id);
    const last = history.at(-1);
    return last?.by === "order" && last.id === announced.id
      ? ORDER.moved(announced.name, index, placed.length)
      : `${announced.name}, ${ORDER.position(index, placed.length)}`;
  };

  const orderCard = (card: LayoutCard, direction: "up" | "down") => {
    const ids = placed.map(({ id }) => id);
    const from = ids.indexOf(card.id);
    const target = direction === "up" ? from - 1 : from + 1;
    ids.splice(from, 1);
    ids.splice(target, 0, card.id);
    change({ type: "order", id: card.id, ids });
    announce(card.id);
    const isAtEnd = target === (direction === "up" ? 0 : ids.length - 1);
    const pressed = isAtEnd ? (direction === "up" ? "down" : "up") : direction;
    focusNext(() => {
      const button = document.querySelector<HTMLElement>(`[data-card-order="${card.id}:${pressed}"]`);
      scrollToCard(button?.closest("section"));
      return button;
    });
  };

  const removeCard = (card: LayoutCard) => {
    const next = placed[placed.findIndex(({ id }) => id === card.id) + 1]?.id ?? null;
    change({ type: "remove", id: card.id });
    announce(card.id);
    if (openedId === card.id) setOpenedId(null);
    return next;
  };

  const asksBeforeRemoving = (card: LayoutCard, askedFrom = ASIDE_ID) => {
    if (!(refills && ordered.length === 1) && cardsUsing(card.id, ordered).length === 0) return false;
    setRemoving({ card, cards: ordered, open: true, focusId: card.id, askedFrom });
    return true;
  };

  const askToRemove = (card: LayoutCard) => {
    movesFocus.current = true;
    setPanel(null);
    change({ type: "drop" });
    if (asksBeforeRemoving(card, menuId(card.id))) return;
    const next = removeCard(card);
    focusNext(() => findCard(next));
  };

  const save = () => {
    const wrong = ordered.filter(isEditableCard).find((card) => problemOf(card) !== null);
    setIsChecked(true);
    if (wrong) {
      openPanel(wrong.id);
      return;
    }
    onSave(
      onGrid.map(({ card, x, y, w, h }) => {
        const before = stored.find(({ id }) => id === card.id);
        const isAutomatic = isEditableCard(card) && !card.model && before && before.kind !== "unsupported" && before.model;
        return {
          ...card,
          ...(isEditableCard(card) && before?.title !== card.title ? { title: card.title.trim() } : {}),
          ...(isAutomatic ? { model: null } : {}),
          grid: { x, y, w, h },
        };
      }),
      new Map([...asked].map(([id, { value, isLost }]) => [id, isLost ? null : value])),
    );
  };

  const cancel = () => {
    if (changed) setConfirming(true);
    else onLeave();
  };

  const undo = () => {
    const changes = changeDraft(draft, { type: "drop" }).history;
    const last = changes.at(-1);
    if (!last) return;
    change({ type: "undo" });
    announce(last.id, last.cards.find(({ id }) => id === last.id));
    if (changes.length === 1) focusNext(() => findCard(last.id));
  };

  const resize = (card: LayoutCard, direction: Direction) => {
    if (gesture) change({ type: "place", kind: kindOf(card), to: resizeStep(gesture.target, direction) });
  };

  const resizeTo = (card: LayoutCard, columns: number) => {
    if (!gesture) return;
    const x = Math.min(gesture.target.x, COLUMNS - columns);
    change({ type: "place", kind: kindOf(card), to: { x, w: columns } });
  };

  const onHandleKey = (event: KeyboardEvent, card: LayoutCard) => {
    if (gesture?.id !== card.id || moving) return;
    const direction = KEYS[event.key];
    if (event.key === "Escape") change({ type: "put_back" });
    else if (!direction) return;
    else if (event.shiftKey) resize(card, direction);
    else change({ type: "move", direction });
    event.preventDefault();
  };

  const modelsOf = (card: LayoutCard, place: Size) => {
    if (isKnownChartCard(card)) return { sizes: chartModelSizes(card.ready), shown: chartModel(place, card.ready, card.model) };
    if (!isKnownCard(card) || kindOf(card) === "harvests") return null;
    if (!catalog && readsOnlyPastFigures(card, ordered)) return null;
    const hasHistory = hasPastValues(card, catalog, ordered);
    return { sizes: numberModelSizes(hasHistory), shown: numberModel(place, hasHistory, card.model) };
  };

  const chooseModel = (card: Card | ChartCard, model: string | undefined) => {
    change({ type: "edit", card: { ...card, model } });
    take(card.id);
  };

  const changeCard = (card: Card | ChartCard) => {
    const from = cardOf(card.id);
    if (!isKnownChartCard(card) || !from || !isKnownChartCard(from) || from.ready.chart === card.ready.chart) {
      change({ type: "edit", card });
      return;
    }
    const models = (leftModels.current[card.id] ??= {});
    models[from.ready.chart] = { model: from.model };
    const before = stored.find(({ id }) => id === card.id);
    const isBefore = before && isKnownChartCard(before) && before.ready.chart === card.ready.chart;
    const left = models[card.ready.chart] ?? (isBefore ? before : undefined);
    change({ type: "edit", card: { ...card, model: left?.model } });
  };

  const modelField = (card: Card | ChartCard, place: Size) => {
    const models = modelsOf(card, place);
    if (!models) return null;
    const fits = (least: Size) => place.w >= least.w && place.h >= least.h;
    const fitting = models.sizes.filter(fits);
    const automatic = fitting.length > 1 ? fitting[0].model : null;
    return (
      <fieldset className="flex flex-col gap-2 max-lg:hidden">
        <legend className="mb-2 font-medium">{EDIT_GRID.model}</legend>
        {models.sizes.map(({ model, ...least }) => (
          <Button
            key={model}
            type="button"
            variant="outline"
            size="sm"
            aria-pressed={model === models.shown}
            aria-disabled={!fits(least) || undefined}
            className="h-auto min-h-8 flex-wrap justify-start whitespace-normal aria-disabled:cursor-not-allowed aria-disabled:border-dashed aria-disabled:text-muted-foreground aria-pressed:bg-secondary"
            onClick={() => {
              if (fits(least)) chooseModel(card, model === automatic ? undefined : model);
            }}
          >
            {MODELS[model]} {fits(least) ? null : <span className="font-normal">{EDIT_GRID.needs(least.w, least.h)}</span>}
          </Button>
        ))}
      </fieldset>
    );
  };

  const controls = ({ card, w, h }: PlacedCard & { card: LayoutCard }) => {
    const name = cardName(card, ordered);
    const isOpen = panel === card.id;
    const isTaken = takenId === card.id;
    return (
      <div className="flex flex-wrap" data-card-taken={isTaken}>
        {isWide
          ? null
          : ORDER_BUTTONS.map(({ direction, Icon }) => (
              <Button
                key={direction}
                type="button"
                variant="ghost"
                size="icon-sm"
                className="max-lg:size-11"
                data-card-order={`${card.id}:${direction}`}
                aria-label={direction === "up" ? ORDER.upName(name) : ORDER.downName(name)}
                disabled={saving || placed.at(direction === "up" ? 0 : -1)?.id === card.id}
                onClick={() => orderCard(card, direction)}
              >
                <Icon aria-hidden="true" />
              </Button>
            ))}
        <Button
          type="button"
          id={handleId(card.id)}
          data-card-handle=""
          variant="ghost"
          size="icon-sm"
          className="cursor-grab touch-none max-lg:hidden"
          aria-label={EDIT_GRID.handle(name)}
          aria-pressed={isTaken && !isOpen}
          aria-describedby={helpId}
          disabled={saving}
          onClick={() => (isTaken ? change({ type: "drop" }) : take(card.id))}
          onKeyDown={(event) => onHandleKey(event, card)}
          onBlur={() => {
            if (isTaken && !isOpen && !moving) change({ type: "drop" });
          }}
        >
          <GripVertical aria-hidden="true" />
        </Button>
        <Popover
          open={isOpen}
          onOpenChange={(open) => {
            setPanel(open ? card.id : null);
            if (open) take(card.id);
            else change({ type: "drop" });
          }}
        >
          <PopoverAnchor virtualRef={anchor} />
          <PopoverTrigger asChild>
            <Button
              type="button"
              id={menuId(card.id)}
              variant="ghost"
              size="icon-sm"
              className="max-lg:size-11"
              aria-label={CARD_MENU.name(name)}
              disabled={saving}
              onClick={(event) => {
                const place = event.currentTarget.getBoundingClientRect();
                anchor.current = { getBoundingClientRect: () => place };
              }}
            >
              <MoreHorizontal aria-hidden="true" />
            </Button>
          </PopoverTrigger>
          <PopoverContent
            onCloseAutoFocus={(event) => {
              if (movesFocus.current) event.preventDefault();
              movesFocus.current = false;
            }}
            align="end"
            aria-label={CARD_MENU.name(name)}
            className="max-h-(--radix-popover-content-available-height) overflow-y-auto"
          >
            <fieldset className="flex flex-col gap-2 max-lg:hidden">
              <legend className="mb-2 font-medium">{EDIT_GRID.move}</legend>
              <div className="flex flex-wrap gap-2">
                {ARROWS.map(({ direction, Icon }) => (
                  <Button
                    key={direction}
                    type="button"
                    variant="outline"
                    size="icon"
                    aria-label={EDIT_GRID.moves[direction]}
                    onClick={() => change({ type: "move", direction })}
                  >
                    <Icon aria-hidden="true" />
                  </Button>
                ))}
              </div>
            </fieldset>
            <fieldset className="flex flex-col gap-2 max-lg:hidden">
              <legend className="mb-2 font-medium">{EDIT_GRID.size}</legend>
              <div className="flex flex-wrap gap-2">
                {SIZES.map(({ value, label }) => (
                  <Button
                    key={value}
                    type="button"
                    variant="outline"
                    size="sm"
                    aria-pressed={w === Number(value) * SIZE_COLUMNS}
                    className="aria-pressed:bg-secondary"
                    onClick={() => resizeTo(card, Number(value) * SIZE_COLUMNS)}
                  >
                    {label}
                  </Button>
                ))}
              </div>
              <div className="grid grid-cols-2 gap-2">
                {SIZE_STEPS.map((direction) => (
                  <Button
                    key={direction}
                    type="button"
                    variant="outline"
                    size="sm"
                    className="h-auto min-h-8 whitespace-normal"
                    onClick={() => resize(card, direction)}
                  >
                    {EDIT_GRID.resizes[direction]}
                  </Button>
                ))}
              </div>
            </fieldset>
            {isEditableCard(card) ? modelField(card, { w, h }) : null}
            {isEditableCard(card) ? (
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="max-md:h-11"
                onClick={() => {
                  movesFocus.current = true;
                  setPanel(null);
                  change({ type: "drop" });
                  openPanel(card.id);
                }}
              >
                {detailsOf(card)}
              </Button>
            ) : null}
            <Button type="button" variant="outline" size="sm" className="max-md:h-11" onClick={() => askToRemove(card)}>
              {CARD_MENU.remove}
            </Button>
          </PopoverContent>
        </Popover>
      </div>
    );
  };

  const chartOf = (cardId: string) => {
    if (asked.has(cardId)) return undefined;
    const read = readOf(cardId);
    if (!read || (read.isPreview && !read.refusal)) return read;
    return { ...read, onRetry: undefined };
  };

  const refusalOf = ({ id }: LayoutCard) => {
    const refused = asked.get(id)?.refusal;
    return refused ? { name: "format", message: refused } : (readOf(id)?.refusal ?? null);
  };

  const aside = () => {
    if (openedCard && !catalog) {
      return catalogQuery.isError ? (
        <ErrorAlert message={CATALOG_FAILED} onRetry={() => void catalogQuery.refetch()} />
      ) : (
        <p role="status">{EDITOR.loading}</p>
      );
    }
    if (openedCard && catalog) {
      return (
        <CardPanel
          key={openedCard.id}
          card={openedCard}
          catalog={catalog}
          readable={openedCard.kind === "chart" ? readableFor(openedCard) : readable}
          refusal={refusalOf(openedCard)}
          isChecked={isChecked}
          disabled={saving}
          onChange={changeCard}
          onRemove={
            stored.some(({ id }) => id === openedCard.id)
              ? undefined
              : () => {
                  if (asksBeforeRemoving(openedCard)) return;
                  removeCard(openedCard);
                  closePanel(openedCard.id);
                }
          }
          onClose={() => closePanel(openedCard.id)}
        />
      );
    }
    if (!hasGallery) return null;
    return (
      <Gallery
        catalog={catalog}
        failed={catalogQuery.isError && !catalogQuery.isFetching}
        isFull={isFull}
        disabled={saving}
        onRetry={() => void catalogQuery.refetch()}
        onAdd={(item) => {
          const card = item.card(crypto.randomUUID());
          change({ type: "add", card });
          settleNew(card);
        }}
        onClose={closeGallery}
      />
    );
  };
  const asideContent = aside();

  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        <PendingButton
          type="button"
          id={SAVE_EDIT_ID}
          size="sm"
          className="max-md:h-11"
          pending={saving}
          pendingLabel={EDIT_GRID.saving}
          disabled={!changed}
          onClick={save}
        >
          {EDIT_GRID.save}
        </PendingButton>
        <Button type="button" variant="outline" size="sm" className="max-md:h-11" disabled={saving} onClick={cancel}>
          {EDIT_GRID.cancel}
        </Button>
        <Button
          type="button"
          variant="outline"
          size="sm"
          className="max-md:h-11"
          disabled={saving || (history.length === 0 && !changed)}
          onClick={undo}
        >
          <Undo2 aria-hidden="true" />
          {EDIT_GRID.undo}
        </Button>
        <Button
          type="button"
          id={ADD_ID}
          variant="outline"
          size="sm"
          className="max-md:h-11"
          aria-expanded={hasGallery}
          aria-controls={hasGallery ? ASIDE_ID : undefined}
          disabled={saving}
          onClick={() => {
            if (hasGallery && !openedCard) closeGallery();
            else {
              setOpenedId(null);
              setHasGallery(true);
              focusPanel();
            }
          }}
        >
          <Plus aria-hidden="true" />
          {EDIT_GRID.add}
        </Button>
        <p id={helpId} className="text-sm text-muted-foreground max-lg:hidden">
          {EDIT_GRID.help}
        </p>
        <p className="text-sm text-muted-foreground lg:hidden">{EDIT_GRID.sizeOnComputer}</p>
      </div>
      {error?.canRetry ? <ErrorAlert message={error.message} onRetry={save} /> : null}
      {error && !error.canRetry ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>{error.message}</AlertDescription>
        </Alert>
      ) : null}
      {firstProblem ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>{firstProblem}</AlertDescription>
        </Alert>
      ) : null}
      <div className="@container/edit">
        <div
          className="flex flex-col gap-4 @min-[53rem]/edit:flex-row-reverse @min-[53rem]/edit:items-start"
          {...dragProps}
        >
          {asideContent ? (
            <aside
              id={ASIDE_ID}
              aria-label={openedCard ? detailsOf(openedCard) : EDIT_GRID.add}
              className="flex max-h-[60dvh] flex-col gap-4 overflow-y-auto surface p-4 @min-[53rem]/edit:sticky @min-[53rem]/edit:top-20 @min-[53rem]/edit:max-h-[calc(100dvh-6rem)] @min-[53rem]/edit:w-64 @min-[53rem]/edit:shrink-0"
              onKeyDown={(event) => {
                if (event.key !== "Escape" || event.defaultPrevented) return;
                if (!event.currentTarget.contains(event.target as Node)) return;
                if (openedCard) closePanel(openedCard.id);
                else closeGallery();
              }}
            >
              {asideContent}
            </aside>
          ) : null}
          <div className="min-w-0 flex-1">
            <DashboardGrid
              placed={placed}
              values={values}
              catalog={catalog}
              fetching={fetching}
              failed={failed}
              controls={controls}
              asked={asked}
              chartOf={chartOf}
            >
              {landing ? (
                <div
                  aria-hidden="true"
                  data-landing=""
                  style={placeStyle(landing)}
                  className="rounded-xl border border-primary/30 bg-primary/10 animate-in fade-in-0 duration-200 motion-reduce:animate-none max-lg:hidden lg:col-(--col) lg:row-(--row)"
                />
              ) : null}
              {placed.map(({ id, x, y, w, h }) => (
                <div
                  key={id}
                  aria-hidden="true"
                  data-card-id={id}
                  style={placeStyle({ x, y, w, h })}
                  className="pointer-events-none relative rounded-xl max-lg:hidden lg:col-(--col) lg:row-(--row) data-dragged:outline-2 data-dragged:outline-primary/40 *:pointer-events-auto *:absolute"
                >
                  <span data-resize="right" className="inset-y-4 -right-1 w-2 cursor-ew-resize" />
                  <span data-resize="bottom" className="inset-x-4 -bottom-1 h-2 cursor-ns-resize" />
                  <span
                    data-resize="corner"
                    className="right-0 bottom-0 size-6 cursor-nwse-resize touch-none after:absolute after:right-1.5 after:bottom-1.5 after:size-2.5 after:rounded-br-sm after:border-r-2 after:border-b-2 after:border-muted-foreground"
                  />
                </div>
              ))}
            </DashboardGrid>
          </div>
        </div>
      </div>
      <p role="status" className="sr-only">
        {announcement()}
      </p>
      {removing ? (
        <RemoveCardDialog
          open={removing.open}
          onOpenChange={(open) => setRemoving((current) => (current ? { ...current, open } : null))}
          card={removing.card}
          cards={removing.cards}
          description={REMOVE.lastDescription(true)}
          canUndo
          onConfirm={() => setRemoving({ ...removing, focusId: removeCard(removing.card) })}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            const { card, focusId, askedFrom } = removing;
            const asker = focusId === card.id ? document.getElementById(askedFrom) : null;
            focusElement((askedFrom === ASIDE_ID ? asker?.querySelector<HTMLElement>("input") : asker) ?? findCard(focusId));
          }}
        />
      ) : null}
      <ConfirmDialog
        open={confirming || guard.asking}
        onOpenChange={(open) => {
          if (open) return;
          setConfirming(false);
          guard.stay();
        }}
        title={EDIT_GRID.discardTitle}
        description={EDIT_GRID.discardDescription}
        cancelLabel={EDIT_GRID.discardCancel}
        confirmLabel={EDIT_GRID.discard}
        onConfirm={guard.asking ? guard.leave : onLeave}
      />
    </>
  );
}
