import type { CardWidth, LayoutCard } from "../api/types";
import { isChartCard } from "./charts";

const COLUMNS = 3;

export function shownWidths(cards: readonly LayoutCard[]): CardWidth[] {
  let used = 0;
  return cards.map((card, index) => {
    const width = card.width ?? 1;
    const start = used + width > COLUMNS ? 0 : used;
    const next = cards.at(index + 1);
    const isLeftAlone =
      start === 0 && width < COLUMNS && next !== undefined && width + (next.width ?? 1) > COLUMNS;
    const shown = isLeftAlone && isChartCard(card) ? COLUMNS : width;
    used = (start + shown) % COLUMNS;
    return shown;
  });
}
