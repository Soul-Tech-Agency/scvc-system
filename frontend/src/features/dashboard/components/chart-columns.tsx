import type { CSSProperties } from "react";

import { cn } from "@/lib/utils";

import type { Catalog, ChartCard, ChartColumn, ChartPoint, ColumnsChart } from "../api/types";
import { scaleOf, shortMoney } from "../lib/chart-scale";
import { columnName, columnShortName, headerOf, seriesName } from "../lib/chart-text";
import { CARD, CHART } from "../lib/texts";
import { ChartMoney } from "./chart-money";

const ROW_HEIGHT = 32;
const SCALE_HEIGHT = 20;
const TWO_SCALES_HEIGHT = 44;
const FEWEST_ROWS = 4;
const WIDER: Partial<Record<ChartColumn["kind"], string>> = { overdue: "1.75fr", later: "1.4fr" };
const SWATCHES = [
  "bg-chart-1",
  "border border-chart-2 bg-[repeating-linear-gradient(135deg,var(--chart-2)_0_2px,transparent_2px_5px)]",
];

export const PLOT_AND_TABLE =
  "grid grid-cols-1 gap-3 @min-[560px]:grid-cols-[minmax(0,1fr)_auto] @min-[560px]:items-start @min-[560px]:gap-7 @min-[800px]:gap-12";

export function plotStyle(rows: number, hasNegative = false): CSSProperties {
  const scales = hasNegative ? TWO_SCALES_HEIGHT : SCALE_HEIGHT;
  return { "--plot": `${Math.max(FEWEST_ROWS, rows) * ROW_HEIGHT - scales}px` } as CSSProperties;
}

function numberOf(point: ChartPoint): number | null {
  return point.value === null ? null : Number(point.value);
}

function Swatch({ index, className }: { index: number; className?: string }) {
  return (
    <span aria-hidden="true" className={cn("inline-block shrink-0 rounded-[3px]", SWATCHES[index], className)} />
  );
}

function Plot({ chart }: { chart: ColumnsChart }) {
  const values = chart.series.map((series) => series.points.map(numberOf));
  const { high, low, range } = scaleOf(values.flat());
  const percent = (value: number) => `${(Math.abs(value) / range) * 100}%`;
  const columns = {
    gridTemplateColumns: chart.columns.map(({ kind }) => `minmax(0,${WIDER[kind] ?? "1fr"})`).join(" "),
  };
  return (
    <div
      aria-hidden="true"
      data-slot="chart-plot"
      className="flex flex-col gap-1 text-xs text-muted-foreground"
      style={plotStyle(chart.columns.length, low < 0)}
    >
      <span>{shortMoney(high)}</span>
      <div className="relative h-37 @min-[560px]:h-(--plot)">
        <span className="absolute inset-x-0 top-0 border-t" />
        <span className="absolute inset-x-0 z-10 border-t border-input" style={{ top: percent(high) }} />
        {low < 0 ? <span className="absolute inset-x-0 bottom-0 border-t" /> : null}
        <div className="absolute inset-0 grid" style={columns}>
          {chart.columns.map((column, index) => (
            <div
              key={columnName(column)}
              className={cn("flex h-full justify-center gap-0.5 px-[3px]", column.in_progress && "bg-muted")}
            >
              {values.map((points, series) => {
                const value = points[index];
                return (
                  <span
                    key={chart.series[series].key}
                    className={cn("relative h-full min-w-0 shrink basis-[22px]", values.length === 1 && "basis-7")}
                  >
                    {value === null ? (
                      <span className="absolute inset-x-0 bottom-0.5 text-center">—</span>
                    ) : value === 0 ? null : (
                      <span
                        data-slot="chart-column"
                        className={cn(
                          "absolute inset-x-0",
                          SWATCHES[series],
                          value < 0 ? "rounded-b-[4px]" : "rounded-t-[4px]",
                        )}
                        style={{
                          height: percent(value),
                          ...(value < 0 ? { top: percent(high) } : { bottom: percent(low) }),
                        }}
                      />
                    )}
                  </span>
                );
              })}
            </div>
          ))}
        </div>
      </div>
      {low < 0 ? <span>{shortMoney(low)}</span> : null}
      <div className="grid text-center" style={columns}>
        {chart.columns.map((column) => (
          <span key={columnName(column)} className={cn(column.in_progress && "font-semibold text-foreground")}>
            {columnShortName(column)}
          </span>
        ))}
      </div>
    </div>
  );
}

function PointCell({ point }: { point: ChartPoint }) {
  if (point.value !== null) return <ChartMoney value={point.value} />;
  return (
    <>
      <span aria-hidden="true">—</span>
      <span className="block text-xs font-normal text-muted-foreground">
        {point.reason === "too_large" ? CARD.tooLarge : CHART.noAccount}
      </span>
    </>
  );
}

export function ChartColumns({
  card,
  chart,
  catalog,
}: {
  card: ChartCard;
  chart: ColumnsChart;
  catalog: Catalog | undefined;
}) {
  const names = chart.series.map((series) => seriesName(series.key, card, catalog));
  const hasLegend = names.length > 1;
  return (
    <div className="flex flex-col gap-2.5">
      {hasLegend ? (
        <div aria-hidden="true" className="flex flex-wrap gap-x-4 gap-y-1 text-sm">
          {names.map((name, index) => (
            <span key={name} className="flex items-center gap-1.5">
              <Swatch index={index} className="size-3" />
              {name}
            </span>
          ))}
        </div>
      ) : null}
      <div className={PLOT_AND_TABLE}>
        <Plot chart={chart} />
        <table className="w-full text-sm @min-[560px]:w-auto @min-[560px]:min-w-62 @min-[800px]:min-w-90">
          <thead className="text-xs text-muted-foreground">
            <tr>
              <th scope="col" className="py-1.5 text-start font-medium">
                {headerOf(card)}
              </th>
              {names.map((name, index) => (
                <th key={name} scope="col" className="py-1.5 ps-3 text-end font-medium @min-[560px]:ps-5">
                  {hasLegend ? <Swatch index={index} className="me-1.5 size-2.5" /> : null}
                  {name}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {chart.columns.map((column, row) => (
              <tr key={columnName(column)} className="border-t align-top">
                <th scope="row" className="py-1.5 text-start font-normal whitespace-nowrap">
                  {columnName(column)}
                  {column.in_progress ? (
                    <span className="block w-0 text-xs/3.5 text-muted-foreground"> {CHART.inProgress}</span>
                  ) : null}
                </th>
                {chart.series.map((series) => (
                  <td key={series.key} className="py-1.5 ps-3 text-end font-medium @min-[560px]:ps-5">
                    <PointCell point={series.points[row]} />
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
