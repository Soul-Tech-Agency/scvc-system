import { TooLargeValue } from "@/components/shared/too-large-value";
import { TOO_LARGE_VALUE_TEXT } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import type { Card, CardValue, Catalog } from "../api/types";
import { formatFigure, productUnitOf, type Figure } from "../lib/figure";
import { CARD } from "../lib/texts";

const CHARACTER_WIDTH = 0.62;

function FigureText({ figure }: { figure: Figure }) {
  if (figure.isTooLarge) return <TooLargeValue explanation={CARD.exactValue(figure.text)} />;
  return <span className={cn(figure.negative && figure.money && "text-destructive")}>{figure.text}</span>;
}

function sizeOf({ text, isTooLarge }: Figure): string {
  const length = isTooLarge ? TOO_LARGE_VALUE_TEXT.length : text.length;
  return `min(1.875rem, calc(100cqw / ${length * CHARACTER_WIDTH}))`;
}

export function CardFigure({ card, value, catalog }: { card: Card; value: CardValue; catalog?: Catalog }) {
  const productUnit = productUnitOf(card, catalog);
  if (value.lines) {
    return (
      <ul className="contents">
        {value.lines.map((line) => (
          <li
            key={line.harvest.id}
            data-card-item=""
            className="flex w-full shrink-0 flex-wrap items-baseline justify-between gap-x-4 border-b py-2 first:pt-0 last:border-b-0 last:pb-0"
          >
            <span className="text-sm wrap-anywhere">{line.harvest.name}</span>
            <span className="ml-auto font-medium whitespace-nowrap tabular-nums">
              <FigureText figure={formatFigure(line.value, line.unit, card.format, productUnit)} />
            </span>
          </li>
        ))}
      </ul>
    );
  }
  if (value.value === null) return null;
  const figure = formatFigure(value.value, value.unit, card.format, productUnit);
  return (
    <p
      data-card-item=""
      style={{ fontSize: sizeOf(figure) }}
      className="leading-9 font-semibold whitespace-nowrap tabular-nums"
    >
      <FigureText figure={figure} />
    </p>
  );
}
