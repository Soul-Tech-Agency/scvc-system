import { TooLargeValue } from "@/components/shared/too-large-value";
import { cn } from "@/lib/utils";

import { formatFigure } from "../lib/figure";
import { CARD } from "../lib/texts";

export function ChartMoney({ value }: { value: string }) {
  const figure = formatFigure(value, "brl", "auto");
  if (figure.isTooLarge) return <TooLargeValue explanation={CARD.exactValue(figure.text)} />;
  return (
    <span className={cn("whitespace-nowrap tabular-nums", figure.negative && "text-destructive")}>
      {figure.text}
    </span>
  );
}
