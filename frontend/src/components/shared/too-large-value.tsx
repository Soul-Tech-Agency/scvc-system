"use client";

import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { TOO_LARGE_VALUE_TEXT, isBeyondSafeInteger } from "@/lib/formatters";
import type { QuantityBase, QuantityUnit } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

export type ExactUnit = "centavos" | "gramas" | "mililitros" | "unidades";

export const APPROXIMATE_TEXT = "(valor aproximado)";
export const UNCOMPUTED_TOTAL_TEXT =
  "O total passa do que o sistema consegue calcular. A margem por saca está certa.";

const WIDE_QUERY = "(min-width: 768px)";

function integerDigits(value: number): string {
  return Number.isInteger(value) ? BigInt(value).toString() : String(value);
}

export function tooLargeExplanation(digits: string, unit: ExactUnit, approximate: boolean): string {
  const exact = `${digits} ${unit}${approximate ? ` ${APPROXIMATE_TEXT}` : ""}`;
  return `O valor passa do que a tela mostra com exatidão. Valor exato: ${exact}.`;
}

export function moneyTooLargeExplanation(cents: number): string {
  return tooLargeExplanation(integerDigits(cents), "centavos", isBeyondSafeInteger(cents));
}

export function quantityTooLargeExplanation(
  amount: number,
  unit: QuantityUnit,
  base?: QuantityBase,
): string {
  const digits = base === "kg" ? `${integerDigits(amount)}000` : integerDigits(amount);
  const word: ExactUnit = unit === "L" ? "mililitros" : unit === "un" ? "unidades" : "gramas";
  return tooLargeExplanation(digits, word, isBeyondSafeInteger(amount));
}

const TRIGGER_CLASSES =
  "cursor-help rounded-sm text-muted-foreground underline decoration-dotted underline-offset-4 outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background";

export function TooLargeValue({
  explanation,
  className,
}: {
  explanation: string;
  className?: string;
}) {
  const isWide = useMediaQuery(WIDE_QUERY, true);

  return (
    <span className={className}>
      {isWide ? (
        <TooltipProvider>
          <Tooltip>
            <TooltipTrigger asChild>
              <span tabIndex={0} className={TRIGGER_CLASSES}>
                {TOO_LARGE_VALUE_TEXT}
              </span>
            </TooltipTrigger>
            <TooltipContent className="max-w-xs">
              {explanation}
            </TooltipContent>
          </Tooltip>
        </TooltipProvider>
      ) : (
        <Popover>
          <PopoverTrigger className={cn(TRIGGER_CLASSES, "min-h-11")}>
            {TOO_LARGE_VALUE_TEXT}
          </PopoverTrigger>
          <PopoverContent aria-label={TOO_LARGE_VALUE_TEXT} className="max-w-xs text-sm">
            {explanation}
          </PopoverContent>
        </Popover>
      )}
      <span className="sr-only"> {explanation}</span>
    </span>
  );
}

export function UncomputedTotal({ className }: { className?: string }) {
  return <TooLargeValue explanation={UNCOMPUTED_TOTAL_TEXT} className={className} />;
}
