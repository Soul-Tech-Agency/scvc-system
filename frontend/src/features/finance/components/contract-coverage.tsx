import { TriangleAlert } from "lucide-react";

import { EmptyValue } from "@/components/shared/formatted-values";
import { formatQuantity, isQuantityTooLarge } from "@/lib/units";
import { cn } from "@/lib/utils";

import { CONTRACT_KIND_TEXTS, NOT_BY_VALUE_TEXT, type ContractKind } from "../lib/contracts";

export type CoverageUnit = "sc";

const UNIT_WORDS: Readonly<Record<CoverageUnit, string>> = { sc: "sacas" };
const NO_BREAK_SPACE_UNIT = / sc$/;
const ABOVE_TEXT = "Ligado acima do contrato";
const MIN_FILL_PX = 4;

export type CoverageState = "empty" | "partial" | "full" | "above" | "none";

export function coverageState(covered: number, quantity: number): CoverageState {
  if (!(quantity > 0) || isQuantityTooLarge(quantity) || isQuantityTooLarge(covered)) return "none";
  if (covered <= 0) return "empty";
  if (covered > quantity) return "above";
  return covered === quantity ? "full" : "partial";
}

export function coveragePercent(covered: number, quantity: number): number {
  if (!(quantity > 0) || covered <= 0) return 0;
  return Number((BigInt(covered) * BigInt(100)) / BigInt(quantity));
}

function numberOf(amount: number, unit: CoverageUnit): string {
  return formatQuantity(amount, unit).replace(NO_BREAK_SPACE_UNIT, "");
}

function describe(kind: ContractKind, covered: number, quantity: number, unit: CoverageUnit) {
  const words = CONTRACT_KIND_TEXTS[kind];
  const state = coverageState(covered, quantity);
  const percent = coveragePercent(covered, quantity);
  const total = formatQuantity(quantity, unit);
  const figures = `${numberOf(covered, unit)} de ${total}`;
  const spoken = `${numberOf(covered, unit)} de ${numberOf(quantity, unit)} ${UNIT_WORDS[unit]}`;
  const isSale = kind === "sale";
  switch (state) {
    case "empty":
      return {
        state,
        percent,
        text: isSale ? "Nenhuma cobertura" : words.uncovered,
        label: `${isSale ? "Nenhuma cobertura" : words.uncovered}, ${spoken}`,
      };
    case "partial":
      return {
        state,
        percent,
        text: `${figures} · ${percent < 1 ? "menos de 1%" : `${percent}%`}`,
        label: `${isSale ? "Cobertura" : words.covered}: ${spoken}, ${percent < 1 ? "menos de 1%" : `${percent}%`}`,
      };
    case "full":
      return { state, percent: 100, text: `${words.covered} · ${total}`, label: `${words.covered}: ${spoken}, 100%` };
    case "above":
      return { state, percent: 100, text: figures, label: `${ABOVE_TEXT}: ${spoken}` };
    case "none":
      return { state, percent: 0, text: "—" };
  }
}

const FILL_COLOR: Readonly<Record<CoverageState, string>> = {
  empty: "bg-info",
  partial: "bg-info",
  full: "bg-success",
  above: "bg-warning",
  none: "bg-info",
};

export function ContractCoverage({
  covered,
  quantity,
  kind,
  unit = "sc",
  align = "end",
  className,
}: {
  covered: number;
  quantity: number | null;
  kind: ContractKind;
  unit?: CoverageUnit;
  align?: "start" | "end";
  className?: string;
}) {
  if (quantity === null) {
    return <EmptyValue hiddenText={NOT_BY_VALUE_TEXT} className={cn("text-muted-foreground", className)} />;
  }
  const view = describe(kind, covered, quantity, unit);
  if (view.state === "none") {
    return <span className={cn("text-muted-foreground", className)}>{view.text}</span>;
  }
  return (
    <span className={cn("flex flex-col gap-1", align === "end" ? "items-end text-right" : "items-start", className)}>
      <span
        role="img"
        aria-label={view.label}
        className={cn(
          "block h-1.5 w-full max-w-48 overflow-hidden rounded-full bg-muted ring-1 ring-inset ring-border forced-colors:border",
          align === "end" && "ml-auto",
        )}
      >
        {view.state === "empty" ? null : (
          <span
            data-testid="coverage-fill"
            className={cn("block h-full rounded-full forced-colors:bg-[Highlight]", FILL_COLOR[view.state])}
            style={{ width: `${view.percent}%`, minWidth: `${MIN_FILL_PX}px` }}
          />
        )}
      </span>
      <span aria-hidden="true" className="flex flex-col gap-0.5 text-sm tabular-nums">
        {view.state === "above" ? (
          <span className="flex items-center gap-1 font-medium text-warning">
            <TriangleAlert aria-hidden="true" className="size-4 shrink-0" />
            {ABOVE_TEXT}
          </span>
        ) : null}
        <span title={`${formatQuantity(covered, "kg")} de ${formatQuantity(quantity, "kg")}`}>{view.text}</span>
      </span>
    </span>
  );
}
