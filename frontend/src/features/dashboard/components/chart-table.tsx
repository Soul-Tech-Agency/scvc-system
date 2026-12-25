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
  return (
    <table className={cn("w-full text-xs tabular-nums", density !== "tight" && "sm:text-sm")}>
      <thead className="text-xs text-muted-foreground">
        <tr>
          <th scope="col" className={cn("text-start font-medium", row)}>
            {headerOf(card)}
          </th>
          {chart.series.map(({ key }, index) => (
            <th key={key} scope="col" className={cn("ps-3 text-end font-medium", row)}>
              <span className="inline-flex items-center gap-1.5">
                {chart.series.length > 1 ? <Swatch index={index} /> : null}
                {seriesName(key, names)}
              </span>
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {chart.columns.map((column, index) => (
          <tr key={columnName(column)} className="border-t align-top">
            <th scope="row" className={cn("text-start font-normal whitespace-nowrap", row)}>
              {columnName(column)}
              {column.in_progress ? (
                <span className="block w-0 text-xs/3.5 text-muted-foreground"> {CHART.inProgress}</span>
              ) : null}
            </th>
            {chart.series.map(({ key, points }) => (
              <td key={key} className={cn("ps-3 text-end font-medium", row)}>
                <PointValue point={points[index]} />
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}
