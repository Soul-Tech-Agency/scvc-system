import type { ReactNode } from "react";

import { TooLargeValue } from "@/components/shared/too-large-value";
import { cn } from "@/lib/utils";

import type { ChartCard, ChartData, ChartNames } from "../api/chart-types";
import { noteTexts } from "../lib/chart-text";
import { formatFigure } from "../lib/figure";
import { CARD, CHART_NOTES } from "../lib/texts";
import { CHARACTER_WIDTH, SMALLEST_TEXT } from "./card-value";

export type Drawn<Chart extends ChartData> = { card: ChartCard; chart: Chart; names: ChartNames };

export function ChartLine({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <p data-card-item="" className={cn("text-sm wrap-anywhere text-muted-foreground", className)}>
      {children}
    </p>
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

export function ChartMoney({ value }: { value: string }) {
  const figure = formatFigure(value, "brl", "auto");
  if (figure.isTooLarge) return <TooLargeValue explanation={CARD.exactValue(figure.text)} />;
  const [, digits] = figure.text.split("\u00a0");
  return (
    <span
      className={cn("wrap-normal", figure.negative && "text-destructive")}
      style={{ fontSize: `max(${SMALLEST_TEXT}rem, min(1em, calc(100cqi / ${(digits.length * CHARACTER_WIDTH).toFixed(2)})))` }}
    >
      {figure.text.replace("\u00a0", " ")}
    </span>
  );
}
