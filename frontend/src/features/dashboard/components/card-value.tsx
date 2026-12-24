import { TooLargeValue } from "@/components/shared/too-large-value";
import { cn } from "@/lib/utils";

import type { Card, CardValue, Catalog } from "../api/types";
import { formatFigure, productUnitOf, type Figure } from "../lib/figure";
import { CARD } from "../lib/texts";

const LONG_TEXT = 12;
const VERY_LONG_TEXT = 20;

function FigureText({ figure }: { figure: Figure }) {
  if (figure.isTooLarge) return <TooLargeValue explanation={CARD.exactValue(figure.text)} />;
  return <span className={cn(figure.negative && figure.money && "text-destructive")}>{figure.text}</span>;
}

function sizeOf(text: string, card: Pick<Card, "width">): string {
  if (text.length >= VERY_LONG_TEXT) return "text-xl";
  return card.width === 1 && text.length >= LONG_TEXT ? "text-2xl" : "text-3xl";
}

export function CardFigure({ card, value, catalog }: { card: Card; value: CardValue; catalog?: Catalog }) {
  const productUnit = productUnitOf(card, catalog);
  if (value.lines) {
    return (
      <ul className="flex flex-col">
        {value.lines.map((line) => (
          <li
            key={line.harvest.id}
            className="flex flex-wrap items-baseline justify-between gap-x-4 border-b py-2 first:pt-0 last:border-b-0 last:pb-0"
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
    <p className={cn("font-semibold whitespace-nowrap tabular-nums", sizeOf(figure.text, card))}>
      <FigureText figure={figure} />
    </p>
  );
}
