import { cn } from "@/lib/utils";

import type { ChartId } from "../api/chart-types";
import { CHART_DEFINITIONS, type ChartModel } from "../lib/chart-model";
import type { NumberModel } from "../lib/number-model";

const FILLS = {
  first: "fill-chart-1",
  second: "fill-chart-2",
  figure: "fill-foreground",
  text: "fill-muted-foreground/60",
} as const;

type Mark = readonly [x: number, y: number, width: number, height: number, fill: keyof typeof FILLS];

const FLOOR = 20;

function columns(heights: readonly number[], x: number, width: number, step: number, fill: Mark[4] = "first"): Mark[] {
  return heights.map((height, index) => [x + index * step, FLOOR - height, width, height, fill]);
}

const COLUMNS = columns([8, 13, 10, 17], 3, 6, 9);
const PAIRS = [...columns([12, 16, 10, 18], 2, 4, 10), ...columns([8, 12, 14, 11], 6, 4, 10, "second")];
const BARS: Mark[] = [
  [2, 1, 36, 4, "first"],
  [2, 8, 24, 4, "first"],
  [2, 15, 13, 4, "first"],
];
const FIGURE: Mark = [2, 1, 22, 5, "figure"];
const FIGURE_AND_COLUMNS = [FIGURE, ...columns([4, 7, 5, 10], 3, 6, 9)];

const MODEL_MARKS: Record<ChartModel | NumberModel, readonly Mark[]> = {
  number: [[4, 7, 32, 6, "figure"]],
  number_details: [
    [2, 2, 28, 6, "figure"],
    [2, 12, 36, 2, "text"],
    [2, 17, 24, 2, "text"],
  ],
  number_comparison: [
    [2, 2, 28, 6, "figure"],
    [2, 13, 9, 5, "first"],
    [14, 14, 24, 2, "text"],
  ],
  number_chart: FIGURE_AND_COLUMNS,
  chart_small: FIGURE_AND_COLUMNS,
  chart: [[2, 0, 36, 1, "text"], ...COLUMNS],
  chart_table: [
    ...columns([8, 13, 10, 17], 1, 3, 5),
    [24, 3, 15, 2, "text"],
    [24, 8, 15, 2, "text"],
    [24, 13, 15, 2, "text"],
    [24, 18, 15, 2, "text"],
  ],
  bars_top: [
    [2, 1, 36, 3, "first"],
    [2, 7, 24, 3, "first"],
    [2, 13, 13, 3, "first"],
    [2, 18, 18, 2, "text"],
  ],
  bars: [
    [2, 0, 36, 3, "first"],
    [2, 4, 28, 3, "first"],
    [2, 8, 21, 3, "first"],
    [2, 12, 14, 3, "first"],
    [2, 16, 8, 3, "first"],
  ],
};

function Drawing({ marks, className }: { marks: readonly Mark[]; className?: string }) {
  return (
    <svg viewBox="0 0 40 20" aria-hidden="true" data-slot="drawing" className={cn("size-10 h-5 shrink-0", className)}>
      {marks.map(([x, y, width, height, fill]) => (
        <rect key={`${x}-${y}`} x={x} y={y} width={width} height={height} rx={0.5} className={FILLS[fill]} />
      ))}
    </svg>
  );
}

export function KindDrawing({ chart }: { chart: ChartId }) {
  const definition = CHART_DEFINITIONS[chart];
  if (definition.shape === "bars") return <Drawing marks={BARS} />;
  return <Drawing marks={definition.series.length > 1 ? PAIRS : COLUMNS} />;
}

export function ModelDrawing({ model, className }: { model: ChartModel | NumberModel; className?: string }) {
  return <Drawing marks={MODEL_MARKS[model]} className={className} />;
}
