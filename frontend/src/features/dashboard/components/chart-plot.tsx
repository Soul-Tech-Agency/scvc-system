import { TriangleAlert } from "lucide-react";
import type { CSSProperties } from "react";

import { cn } from "@/lib/utils";

import type { ChartColumn, ChartPoint, ColumnsChart, FigureStyle } from "../api/chart-types";
import { scaleOf, shortValue } from "../lib/chart-scale";
import { columnName, columnShortName } from "../lib/chart-text";

const WIDER: Partial<Record<ChartColumn["kind"], string>> = { overdue: "1.75fr", later: "1.4fr" };
const MANY_NAMES = 8;
const FILLS = [
  "bg-chart-1",
  "border border-chart-2 bg-[repeating-linear-gradient(135deg,var(--chart-2)_0_2px,transparent_2px_5px)]",
];

export function Swatch({ index }: { index: number }) {
  return <span aria-hidden="true" className={cn("inline-block size-2.5 shrink-0 rounded-[3px]", FILLS[index])} />;
}

function Missing({ points, style }: { points: readonly ChartPoint[]; style: CSSProperties }) {
  const isTooLarge = points.some(({ reason }) => reason === "too_large");
  return (
    <span className="absolute inset-x-0 flex justify-center" style={style}>
      {isTooLarge ? <TriangleAlert data-slot="chart-too-large" className="mb-0.5 size-3 shrink-0" /> : "—"}
    </span>
  );
}

function nameClass(columns: readonly ChartColumn[], index: number): string {
  if (!columns.some(({ kind }) => kind === "month")) return "";
  const fromEnd = columns.length - 1 - index;
  const isMany = columns.length > MANY_NAMES;
  return cn(
    "flex justify-center whitespace-nowrap",
    fromEnd === 0 && (isMany ? "@max-[24rem]:justify-end" : "@max-[18rem]:justify-end"),
    fromEnd % 2 === 1 && (isMany ? "@max-[24rem]:invisible" : "@max-[18rem]:invisible"),
    fromEnd % 4 === 2 && (isMany ? "@max-[12rem]:invisible" : "@max-[9rem]:invisible"),
  );
}

export function ChartPlot({
  chart,
  figure,
  current,
  bare = false,
  className,
}: {
  chart: ColumnsChart;
  figure?: FigureStyle;
  current?: number;
  bare?: boolean;
  className?: string;
}) {
  const values = chart.series.map(({ points }) =>
    points.map(({ value }) => (value === null ? null : Number(value))),
  );
  const { high, low, range } = scaleOf(values.flat());
  const percent = (value: number) => `${(Math.abs(value) / range) * 100}%`;
  const roomy = high >= -low ? { bottom: percent(low) } : { top: percent(high) };
  const columns = {
    gridTemplateColumns: chart.columns
      .map(({ kind }) => `minmax(0,${(!bare && WIDER[kind]) || "1fr"})`)
      .join(" "),
  };
  return (
    <div
      aria-hidden="true"
      data-slot="chart-plot"
      className="flex min-h-0 grow flex-col gap-1 text-xs text-muted-foreground"
    >
      {bare ? null : <span>{shortValue(high, figure)}</span>}
      <div className={cn("relative", className)}>
        {bare ? null : <span className="absolute inset-x-0 top-0 border-t" />}
        {bare || low === 0 ? null : <span className="absolute inset-x-0 bottom-0 border-t" />}
        <div className="absolute inset-0 grid" style={columns}>
          {chart.columns.map((column, index) => (
            <div
              key={columnName(column)}
              className={cn(
                "relative flex h-full min-w-0 justify-center gap-0.5 px-px",
                (column.in_progress || index === current) && "bg-muted",
              )}
            >
              {values.every((points) => points[index] === null) ? (
                <Missing points={chart.series.map(({ points }) => points[index])} style={roomy} />
              ) : (
                values.map((points, series) => {
                  const value = points[index];
                  return (
                    <span
                      key={chart.series[series].key}
                      className={cn(
                        "relative h-full min-w-0 shrink basis-[22px]",
                        values.length === 1 && "basis-7",
                      )}
                    >
                      {value === null ? (
                        <Missing points={[chart.series[series].points[index]]} style={roomy} />
                      ) : value === 0 ? (
                        <span
                          data-slot="chart-zero"
                          className={cn("absolute inset-x-0 h-0.5", series === 0 ? "bg-chart-1" : "bg-chart-2")}
                          style={{ bottom: percent(low) }}
                        />
                      ) : (
                        <span
                          data-slot="chart-column"
                          className={cn(
                            "absolute inset-x-0 min-h-1.5",
                            FILLS[series],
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
                })
              )}
            </div>
          ))}
        </div>
        <span className="absolute inset-x-0 border-t border-input" style={{ top: percent(high) }} />
      </div>
      {bare || low === 0 ? null : <span>{shortValue(low, figure)}</span>}
      {bare ? null : (
        <div className="@container">
          <div data-slot="chart-names" className="grid text-center" style={columns}>
            {chart.columns.map((column, index) => (
              <span
                key={columnName(column)}
                className={cn(
                  nameClass(chart.columns, index),
                  column.in_progress && "font-semibold text-foreground",
                )}
              >
                {columnShortName(column)}
              </span>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
