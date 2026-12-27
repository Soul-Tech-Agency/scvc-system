"use client";

import { Ban, Lock, TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";

import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";

import type { ChartCard as Card, ChartData, ChartNames, ChartValue, ColumnsChart } from "../api/chart-types";
import { chartModel, chartUnit, currentColumn, isKnownChart, type ChartModel } from "../lib/chart-model";
import {
  accountName,
  chartSentence,
  chartSubtitle,
  chosenWords,
  columnName,
  emptyText,
  missingText,
  seriesName,
  unavailableText,
} from "../lib/chart-text";
import { formatFigure } from "../lib/figure";
import type { Size } from "../lib/grid/geometry";
import { isKnownChartValue } from "../lib/known-chart";
import { BUSY, CARD, CHART } from "../lib/texts";
import { useWidth } from "../lib/use-overflow";
import { CardFrame } from "./card-frame";
import { FigureLine, FigureNumber } from "./card-value";
import { BarsWhole, PeriodLine, TopBars } from "./chart-bars";
import { ChartLine, ChartNotes, PayrollNotice, StaleTime, type Drawn } from "./chart-lines";
import { ChartPlot, Swatch } from "./chart-plot";
import { ChartTable, HiddenTable, PLOT_HEIGHT, PlotWithTable } from "./chart-table";
import { stateAction, StateLines } from "./dashboard-card";
import { UnsupportedBody } from "./unsupported-card";

const SIDE_BY_SIDE = 35;
const SMALL_PLOT_HEIGHT = 3;

type DrawnColumns = Drawn<ColumnsChart>;

function Subtitle({ card, chart, names }: DrawnColumns) {
  const subtitle = chartSubtitle(card, names, chart.chosen);
  return subtitle ? <ChartLine>{subtitle}</ChartLine> : null;
}

function SmallChart(drawn: DrawnColumns) {
  const { card, chart, names } = drawn;
  const current = currentColumn(chart.columns);
  const column = chart.columns[current];
  const isAlone = chart.series.length === 1;
  const figures = chart.series.map((series, index) => {
    const { key } = series;
    const point = series.points[current];
    const name = seriesName(series, names);
    if (point.value === null) {
      return (
        <li key={key} data-card-item="" className="w-full shrink-0 text-sm">
          {isAlone ? null : `${name}: `}— <span className="text-muted-foreground">{missingText(point)}</span>
        </li>
      );
    }
    const figure = formatFigure(point.value, chartUnit(card.ready.chart), "auto");
    if (isAlone) {
      return (
        <li key={key} className="w-full shrink-0">
          <FigureNumber figure={figure} />
        </li>
      );
    }
    const label = (
      <span className="inline-flex items-center gap-1.5">
        <Swatch index={index} />
        {name}
      </span>
    );
    return <FigureLine key={key} name={label} figure={figure} />;
  });
  const chosen = accountName(card.ready, names) ?? chosenWords(card, chart.chosen, false).join(" · ");
  return (
    <>
      {chosen ? (
        <p data-card-item="" data-card-clamp="" className="text-sm wrap-anywhere text-muted-foreground lg:line-clamp-1">
          {chosen}
        </p>
      ) : null}
      <ChartLine>
        {isAlone ? `${seriesName(chart.series[0], names)} · ` : null}
        {columnName(column)}
        {column.in_progress ? ` ${CHART.inProgress}` : null}
      </ChartLine>
      <ul className="contents">{figures}</ul>
      <PayrollNotice notes={chart.notes} />
      <div
        data-card-item=""
        data-card-fill=""
        data-card-height={SMALL_PLOT_HEIGHT}
        className="relative flex flex-col pt-2 lg:grow lg:basis-12"
      >
        <ChartPlot chart={chart} figure={names.figure} current={current} bare className="h-16 lg:h-auto lg:min-h-0 lg:grow" />
        <HiddenTable card={card} chart={chart} names={names} />
      </div>
    </>
  );
}

function Legend({ chart, names }: Pick<DrawnColumns, "chart" | "names">) {
  if (chart.series.length < 2) return null;
  return (
    <div data-card-item="" aria-hidden="true" className="flex flex-wrap gap-x-4 pt-1 text-sm">
      {chart.series.map((series, index) => (
        <span key={series.key} className="flex items-center gap-1.5">
          <Swatch index={index} />
          {seriesName(series, names)}
        </span>
      ))}
    </div>
  );
}

function MediumChart(drawn: DrawnColumns) {
  return (
    <>
      <Subtitle {...drawn} />
      <PayrollNotice notes={drawn.chart.notes} />
      <Legend {...drawn} />
      <PlotWithTable {...drawn} />
      <ChartNotes {...drawn} />
    </>
  );
}

function WholeChart({ fills = false, ...drawn }: DrawnColumns & { fills?: boolean }) {
  const { ref, width, rem } = useWidth<HTMLDivElement>();
  const isWide = width !== null && width >= SIDE_BY_SIDE * rem;
  const table = <ChartTable {...drawn} density={fills ? (isWide ? "compact" : "tight") : "normal"} />;
  return (
    <>
      <div ref={ref} className="relative">
        <p className="sr-only">{chartSentence(drawn.card, drawn.chart)}</p>
      </div>
      <Subtitle {...drawn} />
      <PayrollNotice notes={drawn.chart.notes} />
      {isWide ? (
        <div data-card-item="" data-card-fill="" className={cn("flex gap-7 py-2", fills && "lg:grow")}>
          <div className="flex min-w-0 grow flex-col">
            <ChartPlot chart={drawn.chart} figure={drawn.names.figure} className="min-h-28 grow" />
          </div>
          <div className="shrink-0">{table}</div>
        </div>
      ) : (
        <>
          <div
            data-card-item=""
            data-card-fill=""
            data-card-height={fills ? PLOT_HEIGHT : undefined}
            className={cn("flex flex-col py-2", fills && "lg:grow lg:basis-32")}
          >
            <ChartPlot chart={drawn.chart} figure={drawn.names.figure} className={cn("h-37", fills && "lg:h-auto lg:min-h-0 lg:grow")} />
          </div>
          <div data-card-item="" className="@container">
            {table}
          </div>
        </>
      )}
      <ChartNotes {...drawn} />
    </>
  );
}

function DrawnChart({
  card,
  chart,
  names,
  model = null,
  fills = false,
}: Drawn<ChartData> & { model?: ChartModel | null; fills?: boolean }) {
  if (chart.shape === "bars") {
    if (model === "bars_top") return <TopBars card={card} chart={chart} names={names} />;
    return <BarsWhole card={card} chart={chart} names={names} fills={fills} />;
  }
  if (model === "chart_small") return <SmallChart card={card} chart={chart} names={names} />;
  if (model === "chart") return <MediumChart card={card} chart={chart} names={names} />;
  return <WholeChart card={card} chart={chart} names={names} fills={fills} />;
}

function LoadingChart({ model }: { model: ChartModel | null }) {
  const isSmall = model === "chart_small" || model === "bars_top";
  return (
    <div
      data-card-item=""
      data-card-fill=""
      data-card-height={SMALL_PLOT_HEIGHT}
      className="flex flex-col gap-2 lg:grow lg:basis-12"
    >
      <p className="text-sm text-muted-foreground">{CHART.loading}</p>
      <Skeleton
        className={cn("w-full motion-reduce:animate-none lg:h-auto lg:grow", isSmall ? "h-24" : "h-52")}
      />
    </div>
  );
}

export type ChartCardProps = {
  card: Card;
  place?: Size;
  value?: ChartValue;
  problem?: "failed" | "busy" | null;
  names?: ChartNames;
  dimmed?: boolean;
  staleSince?: string | null;
  menu?: ReactNode;
  onRetry?: () => void;
  retrying?: boolean;
  canEdit?: boolean;
  bare?: boolean;
};

export function ChartCard({
  card,
  place,
  value,
  problem = null,
  names: givenNames = {},
  dimmed = false,
  staleSince = null,
  menu,
  onRetry,
  retrying = false,
  canEdit = false,
  bare = false,
}: ChartCardProps) {
  const isKnown = isKnownChart(card.ready.chart) && (value === undefined || isKnownChartValue(card, value));
  const names: ChartNames = isKnown
    ? { ...givenNames, figure: { unit: chartUnit(card.ready.chart), format: "auto" } }
    : givenNames;
  const wholeModel = bare ? "chart" : null;
  const model = place && isKnown ? chartModel(place, card.ready, card.model) : wholeModel;
  const state = problem ? "failed" : value?.state;
  const chart = !problem && isKnown && state === "ok" ? value?.chart : null;
  const drawn = chart && !chart.empty ? { card, chart, names } : null;

  const body = () => {
    if (!isKnown) return <UnsupportedBody />;
    if (problem) return <StateLines icon={TriangleAlert} main={problem === "busy" ? BUSY : CARD.failed} />;
    if (!value) return <LoadingChart model={model} />;
    if (drawn) return <DrawnChart {...drawn} model={model} fills={place !== undefined} />;
    if (chart) {
      return (
        <>
          <p data-card-item="">{emptyText(card, chart)}</p>
          {chart.shape === "columns" ? (
            <Subtitle card={card} chart={chart} names={names} />
          ) : (
            <PeriodLine card={card} chart={chart} />
          )}
          <PayrollNotice notes={chart.notes} />
          <ChartNotes card={card} chart={chart} names={names} />
        </>
      );
    }
    if (state === "no_permission") {
      return <StateLines icon={Lock} main={CARD.noPermission} help={CARD.noPermissionHelp} />;
    }
    if (state === "unavailable") return <StateLines icon={Ban} main={unavailableText(card, value?.reason?.code)} />;
    return <StateLines icon={TriangleAlert} main={CARD.failed} />;
  };

  return (
    <CardFrame
      id={card.id}
      title={card.title}
      isTitleHidden={bare}
      menu={menu}
      busy={retrying || (!value && !problem)}
      dimmed={dimmed}
      place={place}
      action={state && isKnown ? stateAction(state, { card, canEdit, onRetry, retrying }) : null}
      details={
        drawn
          ? {
              always: place !== undefined && model !== "chart_table" && model !== "bars",
              content: <DrawnChart {...drawn} />,
            }
          : undefined
      }
    >
      <StaleTime since={staleSince} />
      {body()}
    </CardFrame>
  );
}
