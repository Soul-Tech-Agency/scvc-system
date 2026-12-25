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
const LARGEST_TEXT = "1.875rem";
const LINE_TEXT = 0.875;

function FigureText({ figure, short }: { figure: Figure; short: boolean }) {
  if (figure.isTooLarge) return <TooLargeValue explanation={CARD.exactValue(figure.text)} />;
  const color = cn(figure.negative && figure.money && "text-destructive");
  if (!short) return <span className={color}>{figure.text}</span>;
  return (
    <>
      <span aria-hidden="true" className={color}>
        {figure.short}
      </span>
      <span className="sr-only">{figure.text}</span>
    </>
  );
}

function widthOf({ text, isTooLarge }: Figure, fontSize: number): number {
  return isTooLarge ? 0 : text.length * CHARACTER_WIDTH * fontSize;
}

export function FigureNumber({ figure }: { figure: Figure }) {
  const { ref, width, rem } = useWidth<HTMLParagraphElement>();
  const needs = widthOf(figure, SMALLEST_TEXT * rem);
  const narrow = width !== null && width < needs;
  const shown = figure.isTooLarge ? TOO_LARGE_VALUE_TEXT : narrow ? figure.short : figure.text;
  const fitting = width === null ? LARGEST_TEXT : `${width / (shown.length * CHARACTER_WIDTH)}px`;
  return (
    <p
      ref={ref}
      data-card-item=""
      data-card-needs={needs}
      style={{ fontSize: `clamp(${SMALLEST_TEXT}rem, ${fitting}, ${LARGEST_TEXT})` }}
      className={cn("leading-9 font-semibold tabular-nums", !figure.isTooLarge && "whitespace-nowrap")}
    >
      <FigureText figure={figure} short={narrow} />
    </p>
  );
}

export function FigureLine({ name, figure }: { name: ReactNode; figure: Figure }) {
  const { ref, width, rem } = useWidth<HTMLLIElement>();
  const needs = widthOf(figure, LINE_TEXT * rem);
  return (
    <li
      ref={ref}
      data-card-item=""
      data-card-needs={needs}
      className="flex w-full shrink-0 flex-wrap items-baseline justify-between gap-x-4 border-b py-2 first:pt-0 last:border-b-0"
    >
      <span className="text-sm wrap-anywhere">{name}</span>
      <span className="ml-auto font-medium whitespace-nowrap tabular-nums">
        <FigureText figure={figure} short={width !== null && width < needs} />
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
