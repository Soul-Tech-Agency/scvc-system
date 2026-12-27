import { AlertCircle, Info } from "lucide-react";
import type { ReactNode } from "react";

import { Money, Quantity } from "@/components/shared/formatted-values";
import { StatusBadge } from "@/components/shared/status-badge";
import { UncomputedTotal } from "@/components/shared/too-large-value";
import { cn } from "@/lib/utils";

import type { TotalsFigure, TotalsSide } from "../api/contracts-totals";
import { valueLeftText } from "../lib/contracts-by-value";
import { TOTALS_TEXTS, isPartial, unpricedText, type SituationCase } from "../lib/contracts-totals";

export function Sacks({ grams, className }: { grams: number; className?: string }) {
  return <Quantity value={grams} unit="sc" also="kg" abbr className={className} />;
}

export function SacksOnly({ grams, className }: { grams: number; className?: string }) {
  return <Quantity value={grams} unit="sc" abbr className={className} />;
}

export function MoneyFigure({ figure }: { figure: TotalsFigure }) {
  if (figure.value === null) return <UncomputedTotal />;
  return <Money value={figure.value} />;
}

export function UnpricedLine({ figure }: { figure: TotalsFigure }) {
  if (!isPartial(figure)) return null;
  return (
    <span className="flex items-center gap-1 text-sm text-muted-foreground">
      <AlertCircle aria-hidden="true" className="size-4 shrink-0 text-warning" />
      {unpricedText(figure)}
    </span>
  );
}

export function MoneyLine({ label, figure }: { label: string; figure: TotalsFigure }) {
  return (
    <span className="flex flex-col gap-0.5">
      <span className="flex flex-wrap items-baseline gap-x-1.5">
        <span className="text-muted-foreground">{`${label}:`}</span>
        <MoneyFigure figure={figure} />
        {isPartial(figure) ? <span className="text-muted-foreground">{TOTALS_TEXTS.partial}</span> : null}
      </span>
      <UnpricedLine figure={figure} />
    </span>
  );
}

export function SituationBadge({ situation, large = false }: { situation: SituationCase; large?: boolean }) {
  return (
    <span className="flex flex-col items-start gap-1">
      <StatusBadge
        variant={situation.variant}
        icon={situation.icon}
        label={situation.label}
        className="h-auto max-w-full whitespace-normal text-left"
      />
      {situation.detail ? (
        <span className={cn("tabular-nums", large ? "text-base font-semibold" : "text-sm")}>{situation.detail}</span>
      ) : null}
    </span>
  );
}

export function ValueLeftLine({ left }: { left: TotalsSide["by_value"] }) {
  const text = valueLeftText(left);
  return text ? <span className="text-sm text-muted-foreground tabular-nums">{text}</span> : null;
}

export function InfoLine({ children }: { children: ReactNode }) {
  return (
    <p className="flex items-start gap-2 text-sm text-muted-foreground">
      <Info aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
      {children}
    </p>
  );
}

export function PartialNote() {
  return (
    <p className="flex items-start gap-2 text-sm">
      <AlertCircle aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-warning" />
      {TOTALS_TEXTS.partialNote}
    </p>
  );
}
