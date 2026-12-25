import { errorMessage, isApiError } from "@/lib/api/api-error";

import { isBusy, useChartPreviews } from "../api/dashboard";
import type { LayoutCard } from "../api/types";
import { CHOICE_FIELDS } from "./chart-choice";
import { isKnownChartCard, isSameChart } from "./known-chart";
import type { ChartRead } from "./use-chart-queue";

type ChartRefusal = { name: string; message: string };
export type DraftChart = ChartRead & { refusal: ChartRefusal | null };

export function useDraftCharts(
  stored: readonly LayoutCard[],
  cards: readonly LayoutCard[],
): ReadonlyMap<string, DraftChart> {
  const asked = cards.filter(isKnownChartCard).filter((card) => {
    const before = stored.find(({ id }) => id === card.id);
    return !before || !isSameChart(before, card);
  });
  const answers = useChartPreviews(asked);
  return new Map(
    asked.map(({ id }, index) => {
      const { data, error, isFetching, refetch } = answers[index];
      const isRefused = isApiError(error) && error.status === 422;
      const field = isRefused ? CHOICE_FIELDS[error.field?.split("/").at(-1) ?? ""] : undefined;
      return [
        id,
        {
          value: data?.data,
          problem: error && !isFetching ? (isBusy(error) ? "busy" : "failed") : null,
          dimmed: false,
          staleSince: null,
          retrying: false,
          refusal: isRefused ? { name: field ?? "choice.chart", message: errorMessage(error) } : null,
          onRetry: isRefused ? undefined : () => void refetch(),
        },
      ];
    }),
  );
}
