"use client";

import type { ReactNode } from "react";

import { TooLargeValue } from "@/components/shared/too-large-value";
import { TOO_LARGE_VALUE_TEXT } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import type { Card, CardValue, Catalog, LayoutCard } from "../api/types";
import { formatFigure, productUnitOf, type Figure } from "../lib/figure";
import { CARD } from "../lib/texts";
import { useWidth } from "../lib/use-overflow";

export const CHARACTER_WIDTH = 0.62;
export const SMALLEST_TEXT = 0.75;
const SMALLEST_PIXELS = 12;
const LARGEST_TEXT = "1.875rem";
const LINE_TEXT = 0.875;
const CUT = "…";
type Fit = "whole" | "short" | "none";

function FigureText({ figure, fit }: { figure: Figure; fit: Fit }) {
  if (figure.isTooLarge) return <TooLargeValue explanation={CARD.exactValue(figure.text)} />;
  const color = cn(figure.negative && figure.money && "text-destructive");
  if (fit === "whole") return <span className={color}>{figure.text}</span>;
  return (
    <>
      <span aria-hidden="true" className={color}>
        {fit === "short" ? figure.short : CUT}
      </span>
      <span className="sr-only">{figure.text}</span>
    </>
  );
}

function widthOf({ text, isTooLarge }: Figure, fontSize: number): number {
  return isTooLarge ? 0 : text.length * CHARACTER_WIDTH * fontSize;
}

function fitOf(figure: Figure, width: number | null, needs: number): Fit {
  if (width === null || width >= needs) return "whole";
  return width >= figure.short.length * CHARACTER_WIDTH * SMALLEST_PIXELS ? "short" : "none";
}

export function FigureNumber({ figure }: { figure: Figure }) {
  const { ref, width, rem } = useWidth<HTMLParagraphElement>();
  const needs = widthOf(figure, SMALLEST_TEXT * rem);
  const fit = fitOf(figure, width, needs);
  const shown = figure.isTooLarge ? TOO_LARGE_VALUE_TEXT : { whole: figure.text, short: figure.short, none: CUT }[fit];
  const smallest = fit === "short" ? `${SMALLEST_PIXELS}px` : `${SMALLEST_TEXT}rem`;
  const fitting = width === null ? LARGEST_TEXT : `${width / (shown.length * CHARACTER_WIDTH)}px`;
  return (
    <p
      ref={ref}
      data-card-item=""
      data-card-needs={needs}
      style={{ fontSize: `clamp(${smallest}, ${fitting}, ${LARGEST_TEXT})` }}
      className={cn("leading-9 font-semibold tabular-nums transition-none **:transition-none", !figure.isTooLarge && "whitespace-nowrap")}
    >
      <FigureText figure={figure} fit={fit} />
    </p>
  );
}

export function FigureLine({ name, figure }: { name: ReactNode; figure: Figure }) {
  const { ref, width, rem } = useWidth<HTMLLIElement>();
  const needs = widthOf(figure, LINE_TEXT * rem);
  const fit = fitOf(figure, width, needs);
  const fitting = width === null ? 0 : width / (figure.short.length * CHARACTER_WIDTH);
  return (
    <li
      ref={ref}
      data-card-item=""
      data-card-needs={needs}
      className="flex w-full shrink-0 flex-wrap items-baseline justify-between gap-x-4 border-b py-2 first:pt-0 last:border-b-0"
    >
      <span className="text-sm wrap-anywhere">{name}</span>
      <span
        style={fit === "short" ? { fontSize: `min(1em, ${fitting}px)` } : undefined}
        className="ml-auto font-medium whitespace-nowrap tabular-nums transition-none **:transition-none"
      >
        <FigureText figure={figure} fit={fit} />
      </span>
    </li>
  );
}

export function CardFigure({
  card,
  value,
  catalog,
  cards,
}: {
  card: Card;
  value: CardValue;
  catalog?: Catalog;
  cards?: readonly LayoutCard[];
}) {
  const productUnit = productUnitOf(card, catalog, cards);
  if (value.lines) {
    return (
      <ul className="contents">
        {value.lines.map((line) => (
          <FigureLine
            key={line.harvest.id}
            name={line.harvest.name}
            figure={formatFigure(line.value, line.unit, card.format, productUnit)}
          />
        ))}
      </ul>
    );
  }
  if (value.value === null) return null;
  return <FigureNumber figure={formatFigure(value.value, value.unit, card.format, productUnit)} />;
}
