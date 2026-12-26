import type { ReactNode } from "react";

import { TooLargeValue } from "@/components/shared/too-large-value";
import { formatTime } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import type { ChartCard, ChartData, ChartNames, FigureStyle } from "../api/chart-types";
import { MONEY } from "../lib/chart-scale";
import { noteTexts } from "../lib/chart-text";
import { formatFigure } from "../lib/figure";
import { CARD, CHART_NOTES, PANEL } from "../lib/texts";
import { CHARACTER_WIDTH, SMALLEST_TEXT } from "./card-value";

export type Drawn<Chart extends ChartData> = { card: ChartCard; chart: Chart; names: ChartNames };

export function ChartLine({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <p data-card-item="" className={cn("text-sm wrap-anywhere text-muted-foreground", className)}>
      {children}
    </p>
  );
}

export function StaleTime({ since }: { since: string | null | undefined }) {
  if (!since) return null;
  return (
    <div className="relative">
      <p className="sr-only">{PANEL.updatedAt(formatTime(since))}</p>
    </div>
  );
}

export function PayrollNotice({ notes, className }: Pick<ChartData, "notes"> & { className?: string }) {
  if (!notes.includes("payroll_hidden")) return null;
  return <ChartLine className={className}>{CHART_NOTES.payroll_hidden}</ChartLine>;
}

export function ChartNotes({ card, chart, names }: Drawn<ChartData>) {
  const notes = chart.notes.filter((note) => note !== "payroll_hidden");
  return noteTexts({ ...chart, notes }, card, names).map((note) => <ChartLine key={note}>{note}</ChartLine>);
}

export function ChartFigure({ value, figure: { unit, format, productUnit } = MONEY }: { value: string; figure?: FigureStyle }) {
  const figure = formatFigure(value, unit, format, productUnit);
  if (figure.isTooLarge) return <TooLargeValue explanation={CARD.exactValue(figure.text)} />;
  const digits = Math.max(...figure.text.split("\u00a0").map((part) => part.length));
  return (
    <span
      className={cn("wrap-normal", figure.negative && figure.money && "text-destructive")}
      style={{ fontSize: `max(${SMALLEST_TEXT}rem, min(1em, calc(100cqi / ${(digits * CHARACTER_WIDTH).toFixed(2)})))` }}
    >
      {figure.text.replace("\u00a0", " ")}
    </span>
  );
}
