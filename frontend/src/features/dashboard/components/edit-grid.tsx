"use client";

import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp, CircleAlert, GripVertical, MoreHorizontal, Undo2 } from "lucide-react";
import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Popover, PopoverAnchor, PopoverContent, PopoverTrigger } from "@/components/ui/popover";

import type { Catalog, DashboardValues, LayoutCard } from "../api/types";
import { cardTitleId } from "../lib/focus-card";
import { COLUMNS, readingOrder, resizeStep, type Direction, type PlacedCard } from "../lib/grid/geometry";
import { cardsInPlace, kindOf } from "../lib/grid/placed-cards";
import { changeDraft, isSamePlaces, placesOf, useDraft } from "../lib/grid/use-draft";
import { cardName } from "../lib/known-card";
import { CARD_MENU, EDIT_GRID, SIZES } from "../lib/texts";
import { useLeaveGuard } from "../lib/use-leave-guard";
import { useNextFocus } from "../lib/use-next-focus";
import { placeStyle } from "./card-frame";
import { DashboardGrid } from "./dashboard-grid";
import { useDrag } from "./use-drag";

const ARROWS = [
  { direction: "left", Icon: ArrowLeft },
  { direction: "up", Icon: ArrowUp },
  { direction: "down", Icon: ArrowDown },
  { direction: "right", Icon: ArrowRight },
] as const;
const SIZE_STEPS = ["left", "right", "up", "down"] as const;
const KEYS: Partial<Record<string, Direction>> = {
  ArrowLeft: "left",
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowRight: "right",
};
const SIZE_COLUMNS = COLUMNS / SIZES.length;

export const SAVE_EDIT_ID = "salvar-dashboard";

function handleId(cardId: string): string {
  return `card-${cardId}-mover`;
}

export function EditGrid({
  cards,
  values,
  catalog,
  fetching,
  failed,
  saving,
  error,
  onSave,
  onLeave,
}: {
  cards: readonly LayoutCard[];
  values: DashboardValues | undefined;
  catalog: Catalog | undefined;
  fetching: boolean;
  failed: boolean;
  saving: boolean;
  error: { message: string; canRetry: boolean } | null;
  onSave: (cards: LayoutCard[]) => void;
  onLeave: () => void;
}) {
  const [start] = useState(() => cardsInPlace(cards));
  const ordered = start.map(({ card }) => card);
  const [draft, change] = useDraft(start.map(({ id, x, y, w, h }) => ({ id, x, y, w, h })));
  const [panel, setPanel] = useState<string | null>(null);
  const [announced, setAnnounced] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const anchor = useRef({ getBoundingClientRect: () => new DOMRect() });
  const focusNext = useNextFocus();
  const helpId = useId();

  const { gesture, history } = draft;
  const places = placesOf(draft);
  const changed = !isSamePlaces(places, draft.first);
  const guard = useLeaveGuard(changed);
  const cardOf = (cardId: string) => ordered.find(({ id }) => id === cardId);

  const take = (id: string) => {
    change({ type: "take", id });
    setAnnounced(id);
  };

  const { moving, dragProps } = useDrag({
    places,
    disabled: saving,
    onTake: take,
    onPlace: (id, to) => {
      const card = cardOf(id);
      if (card) change({ type: "place", kind: kindOf(card), to });
    },
    onDrop: () => change({ type: "drop" }),
    onPutBack: () => change({ type: "put_back" }),
  });
  const order = readingOrder(moving ? draft.dropped : places).map(({ id }) => id);
  const placed = order.flatMap((id) => {
    const [card, place] = [cardOf(id), places.find((item) => item.id === id)];
    return card && place ? [{ ...place, card }] : [];
  });
  const landing = moving?.mode === "move" ? places.find(({ id }) => id === moving.id) : undefined;

  const takenId = gesture?.id;
  useEffect(() => {
    if (!takenId || moving) return;
    document.getElementById(cardTitleId(takenId))?.closest("section")?.scrollIntoView({ block: "nearest" });
  }, [takenId, places, moving]);

  const describe = ({ id, x, y, w, h }: PlacedCard) => {
    const card = cardOf(id);
    return card ? EDIT_GRID.place(cardName(card, ordered), x + 1, y + 1, w, h) : "";
  };
  const announcedPlace = places.find((place) => place.id === announced);

  const save = () => onSave(placed.map(({ card, x, y, w, h }) => ({ ...card, grid: { x, y, w, h } })));

  const cancel = () => {
    if (changed) setConfirming(true);
    else onLeave();
  };

  const undo = () => {
    const changes = changeDraft(draft, { type: "drop" }).history;
    const last = changes.at(-1);
    if (!last) return;
    change({ type: "undo" });
    setAnnounced(last.id);
    if (changes.length === 1) focusNext(() => document.getElementById(handleId(last.id)));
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

  const controls = ({ card, w }: PlacedCard & { card: LayoutCard }) => {
    const name = cardName(card, ordered);
    const isOpen = panel === card.id;
    const isTaken = takenId === card.id;
    return (
      <div className="flex max-lg:hidden" data-card-taken={isTaken}>
        <Button
          type="button"
          id={handleId(card.id)}
          data-card-handle=""
          variant="ghost"
          size="icon-sm"
          className="cursor-grab touch-none"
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
              variant="ghost"
              size="icon-sm"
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
            align="end"
            aria-label={CARD_MENU.name(name)}
            className="max-h-(--radix-popover-content-available-height) overflow-y-auto"
          >
            <fieldset className="flex flex-col gap-2">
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
            <fieldset className="flex flex-col gap-2">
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
          </PopoverContent>
        </Popover>
      </div>
    );
  };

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
        <p id={helpId} className="text-sm text-muted-foreground max-lg:hidden">
          {EDIT_GRID.help}
        </p>
      </div>
      {error?.canRetry ? <ErrorAlert message={error.message} onRetry={save} /> : null}
      {error && !error.canRetry ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>{error.message}</AlertDescription>
        </Alert>
      ) : null}
      <DashboardGrid
        placed={placed}
        values={values}
        catalog={catalog}
        fetching={fetching}
        failed={failed}
        controls={controls}
        dragProps={dragProps}
      >
        {landing ? (
          <div
            aria-hidden="true"
            data-landing=""
            style={placeStyle(landing)}
            className="rounded-xl border-2 border-dashed border-ring bg-secondary max-lg:hidden lg:col-(--col) lg:row-(--row)"
          />
        ) : null}
        {placed.map(({ id, x, y, w, h }) => (
          <div
            key={id}
            aria-hidden="true"
            data-card-id={id}
            style={placeStyle({ x, y, w, h })}
            className="pointer-events-none relative max-lg:hidden lg:col-(--col) lg:row-(--row) *:pointer-events-auto *:absolute"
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
      <p role="status" className="sr-only">
        {announcedPlace ? describe(announcedPlace) : ""}
      </p>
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
