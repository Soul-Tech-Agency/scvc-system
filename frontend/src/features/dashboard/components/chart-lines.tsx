import type { ReactNode } from "react";

import { TooLargeValue } from "@/components/shared/too-large-value";
import { cn } from "@/lib/utils";

import type { ChartCard, ChartData, ChartNames } from "../api/chart-types";
import { noteTexts } from "../lib/chart-text";
import { formatFigure } from "../lib/figure";
import { CARD, CHART_NOTES } from "../lib/texts";

export type Drawn<Chart extends ChartData> = { card: ChartCard; chart: Chart; names: ChartNames };

export function ChartLine({ children }: { children: ReactNode }) {
  return (
    <p data-card-item="" className="text-sm wrap-anywhere text-muted-foreground">
      {children}
    </p>
  );
}

export function PayrollNotice({ notes }: Pick<ChartData, "notes">) {
  return notes.includes("payroll_hidden") ? <ChartLine>{CHART_NOTES.payroll_hidden}</ChartLine> : null;
}

export function ChartNotes({ card, chart, names }: Drawn<ChartData>) {
  const notes = chart.notes.filter((note) => note !== "payroll_hidden");
  return noteTexts({ ...chart, notes }, card, names).map((note) => <ChartLine key={note}>{note}</ChartLine>);
}

export function ChartMoney({ value }: { value: string }) {
  const figure = formatFigure(value, "brl", "auto");
  if (figure.isTooLarge) return <TooLargeValue explanation={CARD.exactValue(figure.text)} />;
  return <span className={cn(figure.negative && "text-destructive")}>{figure.text.replace("\u00a0", " ")}</span>;
}
