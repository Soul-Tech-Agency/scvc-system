"use client";

import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  Check,
  ChevronDown,
  ChevronUp,
  GripVertical,
  MoreHorizontal,
} from "lucide-react";
import { memo, useRef, type KeyboardEvent } from "react";

import { Button } from "@/components/ui/button";
import { Popover, PopoverAnchor, PopoverContent, PopoverTrigger } from "@/components/ui/popover";

import type { ChartCard } from "../api/chart-types";
import type { Card, Catalog, LayoutCard } from "../api/types";
import { chartModel, chartModelSizes } from "../lib/chart-model";
import { COLUMNS, type Direction, type Size } from "../lib/grid/geometry";
import { kindOf } from "../lib/grid/placed-cards";
import { cardName, isKnownCard } from "../lib/known-card";
import { isEditableCard, isKnownChartCard } from "../lib/known-chart";
import { hasPastValues, numberModel, numberModelSizes, readsOnlyPastFigures } from "../lib/number-model";
import { CARD_MENU, EDIT_GRID, MODELS, ORDER, SIZES } from "../lib/texts";
import type { Run } from "../lib/use-stable-actions";
import { ModelDrawing } from "./chart-drawing";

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
const SIZE_STEPS = ["left", "right", "up", "down"] as const;
const SIZE_COLUMNS = COLUMNS / SIZES.length;

type ControlActions = {
  order: (card: LayoutCard, direction: "up" | "down") => void;
  take: (cardId: string) => void;
  drop: () => void;
  leaveHandle: (cardId: string) => void;
  pressKey: (event: KeyboardEvent, card: LayoutCard) => void;
  setOpen: (cardId: string, open: boolean) => void;
  move: (direction: Direction) => void;
  resize: (card: LayoutCard, direction: Direction) => void;
  resizeTo: (card: LayoutCard, columns: number) => void;
  chooseModel: (card: Card | ChartCard, model: string | undefined) => void;
  openDetails: (cardId: string) => void;
  remove: (card: LayoutCard) => void;
  closeFocus: (event: Event) => void;
};

type ControlsProps = {
  card: LayoutCard;
  cards: readonly LayoutCard[];
  catalog: Catalog | undefined;
  w: number;
  h: number;
  isWide: boolean;
  isFirst: boolean;
  isLast: boolean;
  isOpen: boolean;
  isTaken: boolean;
  disabled: boolean;
  helpId: string;
  on: Run<ControlActions>;
};

export function handleId(cardId: string): string {
  return `card-${cardId}-mover`;
}

export function menuId(cardId: string): string {
  return `card-${cardId}-acoes`;
}

export function detailsOf({ kind }: Card | ChartCard): string {
  return kind === "chart" ? EDIT_GRID.chartDetails : EDIT_GRID.details;
}

function modelsOf(card: LayoutCard, place: Size, cards: readonly LayoutCard[], catalog: Catalog | undefined) {
  if (isKnownChartCard(card)) return { sizes: chartModelSizes(card.ready), shown: chartModel(place, card.ready, card.model) };
  if (!isKnownCard(card) || kindOf(card) === "harvests") return null;
  if (!catalog && readsOnlyPastFigures(card, cards)) return null;
  const hasHistory = hasPastValues(card, catalog, cards);
  return { sizes: numberModelSizes(hasHistory), shown: numberModel(place, hasHistory, card.model) };
}

function ModelField({
  card,
  cards,
  catalog,
  place,
  on,
}: Pick<ControlsProps, "cards" | "catalog" | "on"> & { card: Card | ChartCard; place: Size }) {
  const models = modelsOf(card, place, cards, catalog);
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
          className="h-auto min-h-8 justify-start gap-3 py-1.5 text-left whitespace-normal aria-disabled:cursor-not-allowed aria-disabled:border-dashed aria-disabled:text-muted-foreground aria-pressed:border-primary aria-pressed:bg-secondary"
          onClick={() => {
            if (fits(least)) on("chooseModel", card, model === automatic ? undefined : model);
          }}
        >
          <ModelDrawing model={model} className={fits(least) ? undefined : "opacity-50"} />
          <span className="min-w-0 flex-1">
            {MODELS[model]}{" "}
            {fits(least) ? null : <span className="block font-normal">{EDIT_GRID.needs(least.w, least.h)}</span>}
          </span>
          {model === models.shown ? <Check aria-hidden="true" className="text-primary" /> : null}
        </Button>
      ))}
    </fieldset>
  );
}

export const CardControls = memo(function CardControls({
  card,
  cards,
  catalog,
  w,
  h,
  isWide,
  isFirst,
  isLast,
  isOpen,
  isTaken,
  disabled,
  helpId,
  on,
}: ControlsProps) {
  const name = cardName(card, cards);
  const anchor = useRef({ getBoundingClientRect: () => new DOMRect() });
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
              disabled={disabled || (direction === "up" ? isFirst : isLast)}
              onClick={() => on("order", card, direction)}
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
        disabled={disabled}
        onClick={() => (isTaken ? on("drop") : on("take", card.id))}
        onKeyDown={(event) => on("pressKey", event, card)}
        onBlur={() => on("leaveHandle", card.id)}
      >
        <GripVertical aria-hidden="true" />
      </Button>
      <Popover
        open={isOpen}
        onOpenChange={(open) => on("setOpen", card.id, open)}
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
            disabled={disabled}
            onClick={(event) => {
              const place = event.currentTarget.getBoundingClientRect();
              anchor.current = { getBoundingClientRect: () => place };
            }}
          >
            <MoreHorizontal aria-hidden="true" />
          </Button>
        </PopoverTrigger>
        <PopoverContent
          onClickCapture={(event) => {
            if (!isOpen) event.stopPropagation();
          }}
          onCloseAutoFocus={(event) => on("closeFocus", event)}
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
                  onClick={() => on("move", direction)}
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
                  onClick={() => on("resizeTo", card, Number(value) * SIZE_COLUMNS)}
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
                  onClick={() => on("resize", card, direction)}
                >
                  {EDIT_GRID.resizes[direction]}
                </Button>
              ))}
            </div>
          </fieldset>
          {isEditableCard(card) ? <ModelField card={card} cards={cards} catalog={catalog} place={{ w, h }} on={on} /> : null}
          {isEditableCard(card) ? (
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="max-md:h-11"
              onClick={() => on("openDetails", card.id)}
            >
              {detailsOf(card)}
            </Button>
          ) : null}
          <Button type="button" variant="outline" size="sm" className="max-md:h-11" onClick={() => on("remove", card)}>
            {CARD_MENU.remove}
          </Button>
        </PopoverContent>
      </Popover>
    </div>
  );
});
