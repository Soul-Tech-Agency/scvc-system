import { Fragment } from "react";

import { TooLargeValue } from "@/components/shared/too-large-value";
import { cn } from "@/lib/utils";

import type { ChartCard, ChartNames, ChartPoint, ColumnsChart } from "../api/chart-types";
import { columnName, headerOf, missingText, seriesName } from "../lib/chart-text";
import { formatFigure } from "../lib/figure";
import { CARD, CHART } from "../lib/texts";
import { Swatch } from "./chart-plot";

function PointValue({ point }: { point: ChartPoint }) {
  if (point.value === null) {
    return (
      <>
        <span aria-hidden="true">—</span>
        <span className="block text-xs font-normal text-muted-foreground">{missingText(point)}</span>
      </>
    );
  }
  const figure = formatFigure(point.value, "brl", "auto");
  if (figure.isTooLarge) return <TooLargeValue explanation={CARD.exactValue(figure.text)} />;
  return <span className={cn(figure.negative && "text-destructive")}>{figure.text.replace("\u00a0", " ")}</span>;
}

export function ChartTable({
  card,
  chart,
  names,
  density = "normal",
}: {
  card: ChartCard;
  chart: ColumnsChart;
  names: ChartNames;
  density?: "normal" | "compact" | "tight";
}) {
  const row = density === "normal" ? "py-1.5" : "py-0.5";
  const labels = chart.series.map(({ key }, index) => (
    <span key={key} className="inline-flex items-center gap-1.5">
      {chart.series.length > 1 ? <Swatch index={index} /> : null}
      {seriesName(key, names)}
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
                    <PointValue point={points[index]} />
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
