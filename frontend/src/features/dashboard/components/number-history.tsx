import { ArrowDown, ArrowUp, Lock, TriangleAlert } from "lucide-react";

import { Skeleton } from "@/components/ui/skeleton";
import { MONTH_NAMES, yearMonthParts } from "@/lib/month";

import type { ChartCard, ColumnsChart, FigureStyle, NumberHistory } from "../api/chart-types";
import type { Card, CardValue } from "../api/types";
import { chartSentence, missingText } from "../lib/chart-text";
import { HISTORY_MONTHS, LAST_MONTH, type NumberModel } from "../lib/number-model";
import { CARD, CHART, EMPTY_CHARTS, HISTORY } from "../lib/texts";
import { ChartFigure, ChartLine } from "./chart-lines";
import { ChartPlot } from "./chart-plot";
import { ChartTable, PlotWithTable } from "./chart-table";

type Shown = { card: Card; value: CardValue; answer: NumberHistory };

function monthName(month: string): string {
  return MONTH_NAMES[yearMonthParts(month).month - 1];
}

function styleOf({ format }: Card, { unit }: CardValue): FigureStyle {
  return { unit, format };
}

function chartOf({ id, title, width }: Card): ChartCard {
  const ready: ChartCard["ready"] = { chart: "account_balance_by_month", options: { months: HISTORY_MONTHS } };
  return { id, kind: "chart", title, width, ready };
}

export function drawnMonths(chart: ColumnsChart, isSameToday: boolean): ColumnsChart {
  const count = isSameToday ? chart.columns.length : chart.columns.length - 1;
  const series = chart.series.map((one) => ({ ...one, points: one.points.slice(0, count) }));
  const hasNothing = series.every(({ points }) => points.every(({ value, reason }) => value === null && reason === "no_account"));
  return { ...chart, columns: chart.columns.slice(0, count), series, empty: chart.empty || hasNothing };
}

function DatedAhead({ chart, className }: { chart: ColumnsChart; className?: string }) {
  return chart.notes.includes("money_dated_ahead") ? <ChartLine className={className}>{HISTORY.datedAhead}</ChartLine> : null;
}

function Difference({ difference, month, figure }: { difference: string; month: string; figure: FigureStyle }) {
  const size = Number(difference);
  if (size === 0) return <p data-card-item="" className="text-sm">{HISTORY.same(month)}</p>;
  const Arrow = size > 0 ? ArrowUp : ArrowDown;
  return (
    <p data-card-item="" className="@container text-sm">
      <Arrow aria-hidden="true" className="mr-1.5 inline size-4 align-text-bottom text-muted-foreground" />
      <span className="font-medium tabular-nums">
        <ChartFigure value={difference.replace("-", "")} figure={figure} />
      </span>{" "}
      {size > 0 ? HISTORY.more(month) : HISTORY.less(month)}
    </p>
  );
}

function ComparisonLines({ card, value, chart, answer }: Shown & { chart: ColumnsChart }) {
  const figure = styleOf(card, value);
  const month = monthName(chart.columns[LAST_MONTH].month ?? "");
  const point = chart.series[0].points[LAST_MONTH];
  if (point.value === null && point.reason === "no_account") return <ChartLine>{HISTORY.nothing}</ChartLine>;
  return (
    <>
      <ChartLine className="@container">
        {HISTORY.past(month)} {point.value === null ? missingText(point) : <ChartFigure value={point.value} figure={figure} />}
      </ChartLine>
      <DatedAhead chart={chart} className="text-xs" />
      {answer.comparison && answer.value === value.value ? (
        <Difference difference={answer.comparison.difference} month={month} figure={figure} />
      ) : null}
    </>
  );
}

export function HistoryLines({
  card,
  value,
  model,
  answer,
  failed,
}: Omit<Shown, "answer"> & { model: NumberModel; answer?: NumberHistory; failed: boolean }) {
  const isChart = model === "number_chart";
  if (!failed && !answer) {
    return (
      <div
        data-card-item=""
        data-card-fill={isChart ? "" : undefined}
        className={isChart ? "flex flex-col gap-2 pt-2 lg:grow lg:basis-12" : "pt-1"}
      >
        <span className="sr-only">{isChart ? CHART.loading : CARD.loading}</span>
        <Skeleton
          className={isChart ? "h-37 w-full motion-reduce:animate-none lg:h-auto lg:grow" : "h-10 w-full motion-reduce:animate-none"}
        />
      </div>
    );
  }
  if (!failed && answer?.state === "ok" && answer.chart) {
    if (!isChart) return <ComparisonLines card={card} value={value} chart={answer.chart} answer={answer} />;
    const chart = drawnMonths(answer.chart, answer.value === value.value);
    if (chart.empty) {
      return (
        <>
          <ChartLine>{answer.chart.empty ? EMPTY_CHARTS.account_balance_by_month : HISTORY.noMonths}</ChartLine>
          <DatedAhead chart={chart} />
        </>
      );
    }
    return (
      <>
        <ChartLine>{CHART.months(chart.columns.length)}</ChartLine>
        <PlotWithTable card={chartOf(card)} chart={chart} names={{ figure: styleOf(card, value) }} />
        <DatedAhead chart={chart} />
      </>
    );
  }
  const isHidden = !failed && answer?.state === "no_permission";
  const Icon = isHidden ? Lock : TriangleAlert;
  return (
    <>
      <p data-card-item="" className="flex items-start gap-2 pt-1 text-sm text-muted-foreground">
        <Icon aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
        {isHidden ? HISTORY.noPermission : HISTORY.failed}
      </p>
      {isHidden ? <ChartLine className="pl-6">{CARD.noPermissionHelp}</ChartLine> : null}
    </>
  );
}

export function WholeHistory({ card, value, chart }: { card: Card; value: CardValue; chart: ColumnsChart }) {
  const figure = styleOf(card, value);
  const drawn = { card: chartOf(card), chart, names: { figure } };
  return (
    <>
      <p className="sr-only">{chartSentence(drawn.card, chart)}</p>
      <ChartLine className="pt-3">{CHART.months(chart.columns.length)}</ChartLine>
      <div className="flex flex-col py-2">
        <ChartPlot chart={chart} figure={figure} className="h-37" />
      </div>
      <div className="@container">
        <ChartTable {...drawn} />
      </div>
      <DatedAhead chart={chart} />
    </>
  );
}
