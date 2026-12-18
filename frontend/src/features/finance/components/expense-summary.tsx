import { CalendarClock, Lock } from "lucide-react";
import { useId, type ReactNode } from "react";

import { Money } from "@/components/shared/formatted-values";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import type { ExpenseReport } from "../api/expense-report";
import {
  changeSentence,
  compactRangeLabel,
  formatShare,
  shortChangeSentence,
  topLines,
  type BarLine,
} from "../lib/expense-report";

export const PERSONNEL_NAME = "Pessoal";
export const NO_PERSONNEL_TEXT = "Pessoal: sem permissão para ver. O total não inclui o pessoal.";
export const NO_EXPENSE_TEXT = "Nenhum gasto neste período.";
export const OUTSIDE_HEADING = "Fora dos gastos (não entram no total)";
export const GRAIN_SENTENCE = "A compra de grão é a mercadoria que a empresa revende.";
export const WITHHELD_SENTENCE = "Os impostos retidos são dos produtores, só repassados ao governo.";

export const PAID_EXPLANATION = "Pago: o que saiu no período, com juros, multa e desconto, mais os lançamentos manuais.";

export type SummaryVariant = "screen" | "print";

export type ComparisonNames = {
  previous: string;
  previousHeader: string;
  yearBefore: string | null;
  yearBeforeHeader: string | null;
};

export function offsetSentence(cents: number): string {
  return `Inclui ${formatMoney(cents)} pagos em grão ou insumo (permuta).`;
}

export function comparedUntilSentence(date: string): string {
  return `Comparado até o mesmo dia: ${formatCalendarDate(date)}.`;
}

export function ComparedUntil({ date, variant = "screen" }: { date: string; variant?: SummaryVariant }) {
  return (
    <p className="flex items-center gap-2 text-sm text-muted-foreground">
      {variant === "screen" ? <CalendarClock aria-hidden="true" className="size-4 shrink-0" /> : null}
      {comparedUntilSentence(date)}
    </p>
  );
}

export function NoPermissionLine({ text, variant = "screen" }: { text: string; variant?: SummaryVariant }) {
  return (
    <p className="flex items-center gap-2 text-sm text-muted-foreground">
      {variant === "screen" ? <Lock aria-hidden="true" className="size-4 shrink-0" /> : null}
      {text}
    </p>
  );
}

export function ChangeLine({
  current,
  base,
  name,
  noneWord,
}: {
  current: number;
  base: number;
  name: string;
  noneWord?: string;
}) {
  return <p className="text-sm text-muted-foreground">{changeSentence(current, base, name, noneWord)}</p>;
}

function CategoryBars({ lines, total }: { lines: BarLine[]; total: number }) {
  const biggest = Math.max(...lines.map((line) => line.paid));
  return (
    <ul className="flex flex-col gap-3">
      {lines.map((line) => {
        const share = formatShare(line.paid, total);
        const width = biggest > 0 ? Math.max((line.paid / biggest) * 100, 1) : 0;
        return (
          <li
            key={line.key}
            aria-label={`${line.name}: ${formatMoney(line.paid)}, ${share} do total.`}
            className="grid grid-cols-[auto_1fr] items-center gap-x-4 gap-y-1 md:grid-cols-[minmax(8rem,12rem)_8.5rem_4rem_1fr]"
          >
            <span className="wrap-anywhere md:order-1">{line.name}</span>
            <span className="text-right text-sm tabular-nums md:order-3">{share}</span>
            <span className="tabular-nums md:order-2 md:text-right">
              <Money value={line.paid} />
            </span>
            <span
              aria-hidden="true"
              className="h-2 w-full rounded-sm bg-muted md:order-4 print:border print:bg-transparent"
            >
              <span
                data-testid="expense-bar"
                className="block h-2 rounded-sm bg-chart-1 print:bg-foreground"
                style={{ width: `${width}%` }}
              />
            </span>
          </li>
        );
      })}
    </ul>
  );
}

function OutsideExpenses({ report, previousName }: { report: ExpenseReport; previousName: string }) {
  const headingId = useId();
  const { grain_purchase: grain, withheld_taxes: withheld } = report.outside;
  if (!grain && !withheld) return null;
  const rows = [
    grain ? { key: "grain", name: "Compras de grão", line: grain } : null,
    withheld ? { key: "withheld", name: "Impostos retidos repassados", line: withheld } : null,
  ].filter((row) => row !== null);
  const sentence = [grain ? GRAIN_SENTENCE : null, withheld ? WITHHELD_SENTENCE : null]
    .filter(Boolean)
    .join(" ");
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <h3 id={headingId} className="font-semibold">
        {OUTSIDE_HEADING}
      </h3>
      <ul className="flex flex-col gap-2">
        {rows.map((row) => (
          <li key={row.key} className="flex flex-col gap-x-4 md:grid md:grid-cols-[1fr_auto_auto] md:items-baseline">
            <span>{row.name}</span>
            <span className="tabular-nums md:text-right">
              <Money value={row.line.paid} />
            </span>
            <span className="text-sm text-muted-foreground md:text-right">
              {shortChangeSentence(row.line.paid, row.line.previous_paid, previousName)}
            </span>
          </li>
        ))}
      </ul>
      <p className="max-w-prose text-sm text-muted-foreground">{sentence}</p>
    </section>
  );
}

export function summaryLabel(periodName: string, hasPersonnel: boolean): string {
  return `Gastos pagos em ${periodName}${hasPersonnel ? "" : ", sem pessoal"}`;
}

export function barLinesOf(report: ExpenseReport): BarLine[] {
  const lines: BarLine[] = report.categories.map((line) => ({
    key: line.category_id,
    name: line.category_name,
    paid: line.paid,
  }));
  if (report.personnel) lines.push({ key: "personnel", name: PERSONNEL_NAME, paid: report.personnel.paid });
  return lines;
}

export function ExpenseSummary({
  report,
  periodName,
  names,
  variant = "screen",
  after,
}: {
  report: ExpenseReport;
  periodName: string;
  names: ComparisonNames;
  variant?: SummaryVariant;
  after?: ReactNode;
}) {
  const isPrint = variant === "print";
  const labelId = useId();
  const barsId = useId();
  const { total } = report;
  const hasPersonnel = report.personnel !== null;
  const bars = topLines(barLinesOf(report));
  return (
    <section aria-labelledby={labelId} className="flex flex-col gap-6">
      <div className="flex flex-col gap-1">
        <p id={labelId} className="text-sm font-medium text-muted-foreground">
          {summaryLabel(periodName, hasPersonnel)}
        </p>
        <p className={cn("font-semibold tabular-nums wrap-anywhere", isPrint ? "text-[22pt]" : "text-3xl")}>
          <Money value={total.paid} />
        </p>
        {hasPersonnel ? null : <NoPersonnelLine variant={variant} />}
        <div className="mt-2 flex flex-col gap-1">
          <ChangeLine current={total.paid} base={total.previous_paid} name={names.previous} />
          {names.yearBefore ? (
            <ChangeLine current={total.paid} base={total.year_before_paid} name={names.yearBefore} />
          ) : null}
          {report.compared_until ? <ComparedUntil date={report.compared_until} variant={variant} /> : null}
          {total.offset_paid > 0 ? (
            <p className="text-sm text-muted-foreground">{offsetSentence(total.offset_paid)}</p>
          ) : null}
        </div>
      </div>
      <section aria-labelledby={barsId} className="flex flex-col gap-3">
        <h3 id={barsId} className="font-semibold">
          Onde mais se gastou
        </h3>
        {bars.length > 0 ? (
          <CategoryBars lines={bars} total={total.paid} />
        ) : (
          <p className="text-sm text-muted-foreground">{NO_EXPENSE_TEXT}</p>
        )}
      </section>
      <OutsideExpenses report={report} previousName={isPrint ? compactRangeLabel(report.previous) : names.previous} />
      {after}
      {isPrint ? <p className="text-sm text-muted-foreground">{PAID_EXPLANATION}</p> : null}
    </section>
  );
}

export function NoPersonnelLine({ variant = "screen" }: { variant?: SummaryVariant }) {
  return <NoPermissionLine text={NO_PERSONNEL_TEXT} variant={variant} />;
}
