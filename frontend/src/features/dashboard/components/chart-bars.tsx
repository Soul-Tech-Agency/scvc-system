"use client";

import { TOO_LARGE_VALUE_TEXT } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import type { BarsChart, ChartCard, FigureStyle } from "../api/chart-types";
import { MONEY, rangeOf } from "../lib/chart-scale";
import { barName, chartSentence, chosenWords, leftOutText, periodText, restName, withoutPriceText } from "../lib/chart-text";
import { formatFigure } from "../lib/figure";
import { CHART } from "../lib/texts";
import { useWidth } from "../lib/use-overflow";
import { ChartLine, ChartFigure, ChartNotes, PayrollNotice, type Drawn } from "./chart-lines";

const IN_ONE_LINE = 30;
const TOP = 3;

type DrawnBars = Drawn<BarsChart>;
type Row = { key: string; name: string; value: string; isRest: boolean };

function rowsOf(card: ChartCard, { bars, rest }: BarsChart): Row[] {
  const rows = bars.map(({ key, name, value }) => ({ key, name: barName(name, card), value, isRest: false }));
  if (rest) rows.push({ key: "rest", name: restName(rest.count, card), value: rest.value, isRest: true });
  return rows;
}

export function PeriodLine({ card, chart }: Pick<DrawnBars, "card" | "chart">) {
  const words = [...chosenWords(card, chart.chosen), periodText(card, chart)].filter(Boolean);
  return words.length > 0 ? <ChartLine>{words.join(" · ")}</ChartLine> : null;
}

function WithoutPrice({ chart, clamps = false }: Pick<DrawnBars, "chart"> & { clamps?: boolean }) {
  const text = withoutPriceText(chart);
  if (!text) return null;
  return (
    <p
      data-card-item=""
      data-card-clamp={clamps ? "" : undefined}
      className={cn("text-sm wrap-anywhere text-muted-foreground", clamps && "text-xs lg:line-clamp-1")}
    >
      {text}
    </p>
  );
}

function NameAndValue({
  name,
  value,
  figure,
  clamps = false,
  className = "basis-24",
}: {
  name: string;
  value: string;
  figure?: FigureStyle;
  clamps?: boolean;
  className?: string;
}) {
  return (
    <>
      <span
        data-card-clamp={clamps ? "" : undefined}
        className={cn("min-w-0 flex-1 wrap-anywhere", className, clamps && "lg:line-clamp-1 lg:basis-6 lg:break-all")}
      >
        {name}
      </span>
      <span className="ml-auto text-end font-medium tabular-nums">
        <ChartFigure value={value} figure={figure} />
      </span>
    </>
  );
}

function Total({ total, figure }: Pick<BarsChart, "total"> & { figure?: FigureStyle }) {
  if (!total) return null;
  return (
    <p data-card-item="" className="@container flex flex-wrap gap-x-3 border-t pt-1 text-sm font-semibold">
      <NameAndValue name={CHART.total[total.kind]} value={total.value} figure={figure} className={total.kind === "all" ? "basis-10" : "basis-24"} />
    </p>
  );
}

export function TopBars({ card, chart, names: { figure } }: DrawnBars) {
  const rows = rowsOf(card, chart);
  const top = rows.filter(({ isRest }) => !isRest).slice(0, TOP);
  const others = rows.slice(top.length);
  const hidden = chart.bars.length - top.length + (chart.rest?.count ?? 0) + chart.left_out;
  return (
    <>
      <div className="relative">
        <p className="sr-only">{chartSentence(card, chart)}</p>
      </div>
      <PeriodLine card={card} chart={chart} />
      <PayrollNotice notes={chart.notes} className="text-xs" />
      <WithoutPrice chart={chart} clamps />
      <ul className="contents">
        {top.map(({ key, name, value }) => (
          <li key={key} data-card-item="" className="@container flex w-full shrink-0 flex-wrap gap-x-3 py-px text-sm">
            <NameAndValue name={name} value={value} figure={figure} clamps />
          </li>
        ))}
        {hidden > 0 ? (
          <li data-card-item="" className="relative w-full shrink-0 text-sm text-muted-foreground">
            {CHART.more(hidden)}
            <ul className="sr-only">
              {others.map(({ key, name, value }) => (
                <li key={key}>
                  {name} <ChartFigure value={value} figure={figure} />
                </li>
              ))}
              {chart.left_out > 0 ? <li>{leftOutText(chart, card)}</li> : null}
            </ul>
          </li>
        ) : null}
      </ul>
      <Total total={chart.total} figure={figure} />
    </>
  );
}

function Bar({ value, high, low, isRest }: { value: number; high: number; low: number; isRest: boolean }) {
  const range = high - low || 1;
  const percent = (size: number) => `${(Math.abs(size) / range) * 100}%`;
  const color = isRest ? "bg-muted-foreground/55" : "bg-chart-1";
  return (
    <span aria-hidden="true" className="relative block h-2.5">
      {value === 0 ? (
        <span
          data-slot="chart-zero"
          className={cn("absolute inset-y-0 w-0.5", color)}
          style={low < 0 ? { right: percent(high) } : { left: 0 }}
        />
      ) : (
        <span
          data-slot="chart-bar"
          className={cn("absolute inset-y-0 min-w-1.5", color, value < 0 ? "rounded-l-[4px]" : "rounded-r-[4px]")}
          style={{ width: percent(value), ...(value < 0 ? { right: percent(high) } : { left: percent(low) }) }}
        />
      )}
      {low < 0 ? (
        <span className="absolute top-0 -bottom-0.5 border-l border-input" style={{ right: percent(high) }} />
      ) : null}
    </span>
  );
}

function widestText(values: readonly string[], { unit, format }: FigureStyle = MONEY): number {
  return Math.max(
    ...values.map((value) => {
      const { text, isTooLarge } = formatFigure(value, unit, format);
      return isTooLarge ? TOO_LARGE_VALUE_TEXT.length : text.length;
    }),
  );
}

export function BarsWhole({ card, chart, names, fills }: DrawnBars & { fills: boolean }) {
  const { ref, width, rem } = useWidth<HTMLDivElement>();
  const { figure } = names;
  const rows = rowsOf(card, chart);
  const sizes = rows.map(({ value }) => Number(value));
  const { high, low } = rangeOf(sizes);
  const isOneLine = width !== null && width >= IN_ONE_LINE * rem;
  const columns = `minmax(0,2fr) minmax(0,3fr) ${widestText(rows.map(({ value }) => value), figure) + 1}ch`;
  return (
    <>
      <div ref={ref} className="relative">
        <p className="sr-only">{chartSentence(card, chart)}</p>
      </div>
      <PeriodLine card={card} chart={chart} />
      <PayrollNotice notes={chart.notes} />
      <ul className="contents">
        {rows.map(({ key, name, value, isRest }, index) => {
          const bar = <Bar value={sizes[index]} high={high} low={low} isRest={isRest} />;
          if (!isOneLine) {
            return (
              <li key={key} data-card-item="" className="@container w-full shrink-0 py-0.5 text-sm">
                <span className="flex flex-wrap gap-x-3">
                  <NameAndValue name={name} value={value} figure={figure} clamps={fills} />
                </span>
                {bar}
              </li>
            );
          }
          return (
            <li
              key={key}
              data-card-item=""
              className="@container grid w-full shrink-0 items-center gap-x-3 py-1.5 text-sm"
              style={{ gridTemplateColumns: columns }}
            >
              <span
                data-card-clamp={fills ? "" : undefined}
                className={cn("wrap-anywhere", fills && "lg:line-clamp-1 lg:break-all")}
              >
                {name}
              </span>
              {bar}
              <span className="text-end font-medium tabular-nums">
                <ChartFigure value={value} figure={figure} />
              </span>
            </li>
          );
        })}
      </ul>
      {chart.left_out > 0 ? <ChartLine>{leftOutText(chart, card)}</ChartLine> : null}
      <Total total={chart.total} figure={figure} />
      <WithoutPrice chart={chart} />
      <ChartNotes card={card} chart={chart} names={names} />
    </>
  );
}
