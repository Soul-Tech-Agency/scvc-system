import { Fragment } from "react";

import { cn } from "@/lib/utils";

import type { ChartPoint, ColumnsChart, FigureStyle } from "../api/chart-types";
import { chartSentence, columnName, headerOf, missingText, seriesName } from "../lib/chart-text";
import { CHART } from "../lib/texts";
import { ChartFigure, type Drawn } from "./chart-lines";
import { ChartPlot, Swatch } from "./chart-plot";

export const PLOT_HEIGHT = 8;

function PointValue({ point, figure }: { point: ChartPoint; figure?: FigureStyle }) {
  if (point.value === null) {
    return (
      <>
        <span aria-hidden="true">—</span>
        <span className="block text-xs font-normal text-muted-foreground">{missingText(point)}</span>
      </>
    );
  }
  return <ChartFigure value={point.value} figure={figure} />;
}

export function ChartTable({
  card,
  chart,
  names,
  density = "normal",
}: Drawn<ColumnsChart> & { density?: "normal" | "compact" | "tight" }) {
  const row = density === "normal" ? "py-1.5" : "py-0.5";
  const labels = chart.series.map((series, index) => (
    <span key={series.key} className="inline-flex items-center gap-1.5">
      {chart.series.length > 1 ? <Swatch index={index} /> : null}
      {seriesName(series, names)}
    </span>
  ));
  return (
    <table
      role="table"
      className={cn("w-full text-xs tabular-nums @max-[17rem]:block", density !== "tight" && "sm:text-sm")}
    >
      <thead role="rowgroup" className="text-xs text-muted-foreground @max-[17rem]:sr-only">
        <tr role="row">
          <th role="columnheader" scope="col" className={cn("text-start font-medium", row)}>
            {headerOf(card)}
          </th>
          {labels.map((label) => (
            <th key={label.key} role="columnheader" scope="col" className={cn("ps-3 text-end font-medium", row)}>
              {label}
            </th>
          ))}
        </tr>
      </thead>
      <tbody role="rowgroup" className="@max-[17rem]:block">
        {chart.columns.map((column, index) => (
          <Fragment key={columnName(column)}>
            <tr role="row" className="border-t align-top @max-[17rem]:block">
              <th
                role="rowheader"
                scope="row"
                className={cn("text-start font-normal whitespace-nowrap @max-[17rem]:block", row)}
              >
                {columnName(column)}
                {column.in_progress ? <span className="sr-only"> {CHART.inProgress}</span> : null}
              </th>
              {chart.series.map(({ key, points }, series) => (
                <td
                  key={key}
                  role="cell"
                  className={cn(
                    "ps-3 text-end font-medium",
                    "@max-[17rem]:flex @max-[17rem]:flex-wrap @max-[17rem]:justify-between @max-[17rem]:gap-x-3 @max-[17rem]:ps-0",
                    row,
                  )}
                >
                  <span
                    aria-hidden="true"
                    data-slot="chart-series"
                    className="hidden font-normal text-muted-foreground @max-[17rem]:block"
                  >
                    {labels[series]}
                  </span>
                  <span className="@max-[17rem]:ml-auto">
                    <PointValue point={points[index]} figure={names.figure} />
                  </span>
                </td>
              ))}
            </tr>
            {column.in_progress ? (
              <tr aria-hidden="true" className="@max-[17rem]:block">
                <td colSpan={chart.series.length + 1} className="text-xs/3.5 text-muted-foreground @max-[17rem]:block">
                  {CHART.inProgress}
                </td>
              </tr>
            ) : null}
          </Fragment>
        ))}
      </tbody>
    </table>
  );
}

export function HiddenTable(drawn: Drawn<ColumnsChart>) {
  return (
    <div className="sr-only">
      <p>{chartSentence(drawn.card, drawn.chart)}</p>
      <ChartTable {...drawn} />
    </div>
  );
}

export function PlotWithTable(drawn: Drawn<ColumnsChart>) {
  return (
    <div
      data-card-item=""
      data-card-fill=""
      data-card-height={PLOT_HEIGHT}
      className="relative flex flex-col py-2 lg:grow lg:basis-32"
    >
      <ChartPlot chart={drawn.chart} figure={drawn.names.figure} className="h-37 lg:h-auto lg:min-h-0 lg:grow" />
      <HiddenTable {...drawn} />
    </div>
  );
}
