"use client";

import { ChartColumn } from "lucide-react";
import { useId, useRef, useState } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { PeriodFilter } from "@/components/shared/period-filter";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { Button } from "@/components/ui/button";
import {
  Table,
  TableBody,
  TableCell,
  TableFooter,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { periodDateParams, periodLabel, type PeriodValue, todayInBrasilia, usePeriodParams } from "@/lib/period";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import { useCategoryReport, type CategoryReportLine } from "../api/categories";
import type { CategoryKind } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";

export const REPORT_TEXTS = {
  title: "Resumo por categoria",
  description: "O que venceu e o que foi pago ou recebido em cada categoria.",
  emptyTitle: "Nada neste período",
  emptyDescription:
    "Nenhuma conta venceu e nada foi pago ou recebido neste período. Escolha outro período.",
  explanation:
    "Vence: o valor das parcelas com data no período. Pago ou recebido: o que entrou ou saiu das contas no período, com juros, multa e desconto, mais os lançamentos manuais.",
  difference: "Recebido menos pago no período:",
};

type SectionText = {
  heading: string;
  caption: string;
  doneHeader: string;
  doneShort: string;
  totalLabel: string;
};

const SECTIONS: Readonly<Record<CategoryKind, SectionText>> = {
  expense: {
    heading: "Despesas",
    caption: "Despesas por categoria no período",
    doneHeader: "Pago no período",
    doneShort: "Pago",
    totalLabel: "Total das despesas",
  },
  income: {
    heading: "Receitas",
    caption: "Receitas por categoria no período",
    doneHeader: "Recebido no período",
    doneShort: "Recebido",
    totalLabel: "Total das receitas",
  },
};

const DUE_HEADER = "Vence no período";
const DUE_SHORT = "Vence";
const DEFAULT_PERIOD = "mes";

type Totals = { due: number; done: number };

function totalsOf(lines: readonly CategoryReportLine[]): Totals {
  return lines.reduce(
    (sum, line) => ({ due: sum.due + line.due, done: sum.done + line.done }),
    { due: 0, done: 0 },
  );
}

function isQuiet(line: CategoryReportLine): boolean {
  return line.due === 0 && line.done === 0;
}

function SectionTable({
  kind,
  lines,
  totals,
  isDesktop,
}: {
  kind: CategoryKind;
  lines: readonly CategoryReportLine[];
  totals: Totals;
  isDesktop: boolean;
}) {
  const headingId = useId();
  const text = SECTIONS[kind];
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <h2 id={headingId} className="text-lg font-semibold">
        {text.heading}
      </h2>
      {isDesktop ? (
        <div className="rounded-lg border">
          <Table>
            <caption className="sr-only">{text.caption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="rounded-tl-lg bg-muted px-3">
                  Categoria
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  {DUE_HEADER}
                </TableHead>
                <TableHead scope="col" className="rounded-tr-lg bg-muted px-3 text-right">
                  {text.doneHeader}
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {lines.map((line) => (
                <TableRow
                  key={line.category_id}
                  className={cn("h-10", isQuiet(line) && "text-muted-foreground")}
                >
                  <TableCell className="px-3 whitespace-normal wrap-anywhere">{line.category_name}</TableCell>
                  <TableCell className="px-3 text-right tabular-nums">
                    <Money value={line.due} />
                  </TableCell>
                  <TableCell className="px-3 text-right tabular-nums">
                    <Money value={line.done} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
            <TableFooter>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="row" className="px-3 font-semibold">
                  {text.totalLabel}
                </TableHead>
                <TableCell className="px-3 text-right font-semibold tabular-nums">
                  <Money value={totals.due} />
                </TableCell>
                <TableCell className="px-3 text-right font-semibold tabular-nums">
                  <Money value={totals.done} />
                </TableCell>
              </TableRow>
            </TableFooter>
          </Table>
        </div>
      ) : (
        <ul aria-label={text.caption} className="divide-y rounded-lg border">
          {lines.map((line) => (
            <li
              key={line.category_id}
              className={cn("flex flex-col gap-1 p-3", isQuiet(line) && "text-muted-foreground")}
            >
              <h3 className="font-medium wrap-anywhere">{line.category_name}</h3>
              <dl className="grid grid-cols-[auto_1fr] gap-x-4 text-sm">
                <dt>{DUE_SHORT}</dt>
                <dd className="text-right">
                  <Money value={line.due} />
                </dd>
                <dt>{text.doneShort}</dt>
                <dd className="text-right">
                  <Money value={line.done} />
                </dd>
              </dl>
            </li>
          ))}
          <li className="flex flex-col gap-1 bg-muted/50 p-3">
            <h3 className="font-semibold">{text.totalLabel}</h3>
            <dl className="grid grid-cols-[auto_1fr] gap-x-4 text-sm font-semibold">
              <dt>{DUE_SHORT}</dt>
              <dd className="text-right">
                <Money value={totals.due} />
              </dd>
              <dt>{text.doneShort}</dt>
              <dd className="text-right">
                <Money value={totals.done} />
              </dd>
            </dl>
          </li>
        </ul>
      )}
    </section>
  );
}

function SectionSkeleton({ kind }: { kind: CategoryKind }) {
  return (
    <section className="flex flex-col gap-3">
      <h2 className="text-lg font-semibold">{SECTIONS[kind].heading}</h2>
      <LoadingState rows={4} mobileRows={4} />
    </section>
  );
}

function CategoryReport() {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const periodRef = useRef<HTMLDivElement>(null);
  const period = usePeriodParams({ defaultPreset: DEFAULT_PERIOD });
  const [today] = useState(() => todayInBrasilia());
  const [announceFor, setAnnounceFor] = useState<string | null>(null);
  const range = periodDateParams(period.value, today);
  const report = useCategoryReport(
    { from: range.from ?? today, to: range.to ?? today },
    { enabled: Boolean(range.from && range.to) },
  );

  if (isForbidden(report.error)) return <ForbiddenState />;

  const changePeriod = (next: PeriodValue) => {
    period.setValue(next);
    setAnnounceFor(periodLabel(next));
  };

  const openPeriod = () => {
    const button = periodRef.current?.querySelector("button");
    button?.focus();
    button?.click();
  };

  const lines = report.data ?? [];
  const expenses = lines.filter((line) => line.kind === "expense");
  const incomes = lines.filter((line) => line.kind === "income");
  const expenseTotals = totalsOf(expenses);
  const incomeTotals = totalsOf(incomes);
  const isEmpty = lines.every(isQuiet);
  const busy = report.isFetching && report.data !== undefined;
  const status =
    announceFor && !report.isFetching && report.data ? `Resumo atualizado para ${announceFor}` : "";

  let content;
  if (report.isPending && !report.data) {
    content = (
      <div className="flex flex-col gap-8">
        <SectionSkeleton kind="expense" />
        <SectionSkeleton kind="income" />
      </div>
    );
  } else if (report.error) {
    content = (
      <ErrorAlert message={errorMessage(report.error)} onRetry={() => void report.refetch()} />
    );
  } else if (isEmpty) {
    content = (
      <div className="rounded-lg border">
        <EmptyState
          icon={ChartColumn}
          title={REPORT_TEXTS.emptyTitle}
          description={REPORT_TEXTS.emptyDescription}
          action={
            <Button type="button" variant="outline" onClick={openPeriod}>
              Mudar o período
            </Button>
          }
        />
      </div>
    );
  } else {
    const showDifference = expenseTotals.done !== 0 || incomeTotals.done !== 0;
    content = (
      <div aria-busy={busy || undefined} className={cn("flex flex-col gap-8", busy && "opacity-60")}>
        <SectionTable kind="expense" lines={expenses} totals={expenseTotals} isDesktop={isDesktop} />
        <SectionTable kind="income" lines={incomes} totals={incomeTotals} isDesktop={isDesktop} />
        <div className="flex flex-col gap-2">
          {showDifference ? (
            <p className="font-medium">
              {`${REPORT_TEXTS.difference} `}
              <Money value={incomeTotals.done - expenseTotals.done} />
            </p>
          ) : null}
          <p className="max-w-prose text-sm text-muted-foreground">{REPORT_TEXTS.explanation}</p>
        </div>
      </div>
    );
  }

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col">
      <PageHeader title={REPORT_TEXTS.title} description={REPORT_TEXTS.description} />
      <p role="status" className="sr-only">
        {status}
      </p>
      <div ref={periodRef} className="mb-6">
        <FilterBar<{ period: PeriodValue }>
          values={{ period: period.value }}
          onChange={(next) => changePeriod(next.period)}
          renderFilters={(draft, change) => (
            <FilterField kind="period">
              <PeriodFilter value={draft.period} onChange={(next) => change({ period: next })} />
            </FilterField>
          )}
          filterCount={1}
          activeCount={0}
          isFiltered={false}
          onClear={() => undefined}
        />
      </div>
      {content}
    </div>
  );
}

export function CategoryReportPage() {
  const canRead = useCan("finance_report:read");
  return canRead ? <CategoryReport /> : <ForbiddenState />;
}
