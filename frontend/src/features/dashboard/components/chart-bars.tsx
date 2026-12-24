import { cn } from "@/lib/utils";

import type { BarsChart, ChartCard } from "../api/types";
import { CHART } from "../lib/texts";
import { ChartMoney } from "./chart-money";

type Bar = { key: string; name: string; value: string; isRest: boolean };

function barsOf(card: ChartCard, { bars, rest }: BarsChart): Bar[] {
  const others = card.ready.chart === "balance_by_account" ? CHART.otherAccounts : CHART.otherCategories;
  return [
    ...bars.map(({ key, name, value }) => ({
      key,
      name: "text" in name ? name.text : CHART.personnel,
      value,
      isRest: false,
    })),
    ...(rest ? [{ key: "rest", name: others(rest.count), value: rest.value, isRest: true }] : []),
  ];
}

export function ChartBars({ card, chart }: { card: ChartCard; chart: BarsChart }) {
  const bars = barsOf(card, chart);
  const sizes = bars.map((bar) => Number(bar.value));
  const high = Math.max(0, ...sizes);
  const low = Math.min(0, ...sizes);
  const range = high - low || 1;
  const percent = (value: number) => `${(Math.abs(value) / range) * 100}%`;
  return (
    <div className="flex flex-col text-sm">
      <ul>
        {bars.map((bar, index) => (
          <li
            key={bar.key}
            className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 gap-y-1 py-1.5 @min-[560px]:grid-cols-[170px_minmax(0,1fr)_auto]"
          >
            <span className="wrap-anywhere">{bar.name}</span>
            <span aria-hidden="true" className="relative order-last col-span-full h-2.5 @min-[560px]:order-none @min-[560px]:col-auto">
              {sizes[index] === 0 ? null : (
                <span
                  data-slot="chart-bar"
                  className={cn(
                    "absolute inset-y-0",
                    bar.isRest ? "bg-muted-foreground/55" : "bg-chart-1",
                    sizes[index] < 0 ? "rounded-l-[4px]" : "rounded-r-[4px]",
                  )}
                  style={{
                    width: percent(sizes[index]),
                    ...(sizes[index] < 0 ? { right: percent(high) } : { left: percent(low) }),
                  }}
                />
              )}
              {low < 0 ? (
                <span className="absolute -inset-y-1 border-l border-input" style={{ left: percent(low) }} />
              ) : null}
            </span>
            <span className="text-end font-medium">
              <ChartMoney value={bar.value} />
            </span>
          </li>
        ))}
      </ul>
      {chart.total ? (
        <p className="mt-1.5 flex justify-between gap-3 border-t pt-2.5 font-semibold">
          <span>{chart.total.kind === "all" ? CHART.total : CHART.totalWithoutPersonnel}</span>
          <ChartMoney value={chart.total.value} />
        </p>
      ) : null}
    </div>
  );
}
