"use client";

import { Info, Presentation, Printer } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { todayInBrasilia } from "@/lib/period";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import { forgivenOf, useExpenseReport, type ExpenseReport, type ExpenseReportForgivenFields } from "../api/expense-report";
import {
  expensePeriodLabel,
  expensePeriodQuery,
  expensePeriodRange,
  rangeLabel,
  sameRange,
  type ExpensePeriod,
} from "../lib/expense-report";
import { FINANCE_PATHS } from "../lib/paths";
import { useExpensePeriod } from "../lib/use-expense-period";
import { isForbidden } from "../lib/page-errors";
import { ExpenseCategoryTable } from "./expense-category-table";
import { ForgivenSummary, ForgivenTable } from "./expense-forgiven";
import { ComparedUntil, ExpenseSummary, NO_EXPENSE_TEXT, type ComparisonNames } from "./expense-summary";
import { ReportPeriodPicker } from "./report-period-picker";
import { TopSuppliersTable } from "./top-suppliers-table";

export const EXPENSE_REPORT_TEXTS = {
  title: "Relatório de gastos",
  emptyDescription: "Nem nos períodos comparados. Escolha outro período.",
  changePeriod: "Mudar o período",
};

export const PRINT_ACTION = "Imprimir ou salvar PDF";

export function expensePrintHref(period: ExpensePeriod): string {
  return `${FINANCE_PATHS.expenseReportPrint}?${expensePeriodQuery(period)}`;
}

export function descriptionOf(companyName: string | undefined): string {
  return `Quanto ${companyName ?? "a empresa"} gastou, em quê, e a comparação com antes.`;
}

export function notEndedSentence(lastDay: string): string {
  return `Este período ainda não terminou: os valores vão mudar até ${formatCalendarDate(lastDay)}.`;
}

export function comparisonNames(report: ExpenseReport): ComparisonNames {
  const cut = report.compared_until !== null;
  const previous = rangeLabel(report.previous);
  const previousHeader = `Comparado com ${rangeLabel(report.previous, { short: cut })}`;
  if (sameRange(report.previous, report.year_before)) {
    return { previous, previousHeader, yearBefore: null, yearBeforeHeader: null };
  }
  return {
    previous,
    previousHeader,
    yearBefore: rangeLabel(report.year_before),
    yearBeforeHeader: `Comparado com ${rangeLabel(report.year_before, { short: cut })}`,
  };
}

export function isEmptyEverywhere(report: ExpenseReport & ExpenseReportForgivenFields): boolean {
  const { total, personnel, outside, suppliers } = report;
  const zero = (a: { paid: number; due: number; previous_paid: number; year_before_paid: number }) =>
    a.paid === 0 && a.due === 0 && a.previous_paid === 0 && a.year_before_paid === 0;
  return (
    report.categories.length === 0 &&
    zero(total) &&
    (personnel === null || zero(personnel)) &&
    outside.grain_purchase === null &&
    outside.withheld_taxes === null &&
    (suppliers === null || (suppliers.top.length === 0 && !suppliers.none && !suppliers.others)) &&
    forgivenOf(report) === null
  );
}

function ReportSkeleton() {
  return (
    <div data-testid="expense-report-loading" className="flex flex-col gap-6">
      <div className="flex flex-col gap-2">
        <Skeleton className="h-4 w-56" />
        <Skeleton className="h-9 w-64" />
        <Skeleton className="h-4 w-80 max-w-full" />
        <Skeleton className="h-4 w-80 max-w-full" />
        <Skeleton className="h-4 w-72 max-w-full" />
      </div>
      <div className="flex flex-col gap-3">
        {Array.from({ length: 6 }, (_, index) => (
          <Skeleton key={index} className="h-5 w-full" />
        ))}
      </div>
      <div className="flex flex-col gap-2">
        {Array.from({ length: 9 }, (_, index) => (
          <Skeleton key={index} className="h-10 w-full" />
        ))}
      </div>
    </div>
  );
}

function ExpenseReportView() {
  const company = useActiveCompany()?.company.name;
  const isPhone = !useMediaQuery("(min-width: 768px)", true);
  const kindRef = useRef<HTMLButtonElement>(null);
  const [today] = useState(() => todayInBrasilia());
  const { period, setPeriod } = useExpensePeriod(today);
  const [announceFor, setAnnounceFor] = useState<string | null>(null);

  const range = expensePeriodRange(period);
  const report = useExpenseReport(range);

  if (isForbidden(report.error)) return <ForbiddenState />;

  const periodName = expensePeriodLabel(period);
  const changePeriod = (next: ExpensePeriod) => {
    setPeriod(next);
    setAnnounceFor(expensePeriodLabel(next));
  };

  const toError =
    isApiError(report.error) && report.error.status === 422 && report.error.field === "to"
      ? report.error.message
      : null;
  const data = report.data;
  const busy = report.isFetching && data !== undefined;
  const status = announceFor && !report.isFetching && data ? `Relatório atualizado para ${announceFor}.` : "";

  let content;
  if (report.isPending && !data) {
    content = <ReportSkeleton />;
  } else if (report.error && !toError) {
    content = <ErrorAlert message={errorMessage(report.error)} onRetry={() => void report.refetch()} />;
  } else if (!data) {
    content = null;
  } else if (isEmptyEverywhere(data)) {
    content = (
      <div className="rounded-lg border">
        <EmptyState
          icon={Presentation}
          headingLevel={2}
          title={NO_EXPENSE_TEXT}
          description={EXPENSE_REPORT_TEXTS.emptyDescription}
          action={
            <Button type="button" variant="outline" onClick={() => kindRef.current?.focus()}>
              {EXPENSE_REPORT_TEXTS.changePeriod}
            </Button>
          }
        />
      </div>
    );
  } else {
    const names = comparisonNames(data);
    const forgiven = forgivenOf(data);
    content = (
      <div aria-busy={busy || undefined} className={cn("flex flex-col gap-8", busy && "opacity-60")}>
        <ExpenseSummary
          report={data}
          periodName={periodName}
          names={names}
          after={forgiven ? <ForgivenSummary forgiven={forgiven} names={names} /> : null}
        />
        <Separator />
        <div className="flex flex-col gap-2">
          <ExpenseCategoryTable report={data} names={names} periodName={periodName} isPhone={isPhone} />
          {data.compared_until ? <ComparedUntil date={data.compared_until} /> : null}
        </div>
        {forgiven ? (
          <ForgivenTable
            forgiven={forgiven}
            names={names}
            periodName={periodName}
            comparedUntil={data.compared_until}
            isPhone={isPhone}
          />
        ) : null}
        <TopSuppliersTable
          report={data}
          previousHeader={names.previousHeader}
          periodName={periodName}
          isPhone={isPhone}
        />
      </div>
    );
  }

  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col">
      <PageHeader
        title={EXPENSE_REPORT_TEXTS.title}
        description={descriptionOf(company)}
        actions={
          <Button asChild variant="outline" className="max-md:h-11 max-md:w-full">
            <Link href={expensePrintHref(period)}>
              <Printer aria-hidden="true" data-icon="inline-start" />
              {PRINT_ACTION}
            </Link>
          </Button>
        }
      />
      <p role="status" className="sr-only">
        {status}
      </p>
      <div className="mb-6 flex flex-col gap-3">
        <ReportPeriodPicker
          value={period}
          today={today}
          onChange={changePeriod}
          toError={toError}
          kindRef={kindRef}
        />
        {range.to >= today ? (
          <Alert>
            <Info aria-hidden="true" />
            <AlertDescription>{notEndedSentence(range.to)}</AlertDescription>
          </Alert>
        ) : null}
      </div>
      {content}
    </div>
  );
}

export function ExpenseReportPage() {
  const canRead = useCan("finance_report:read");
  return canRead ? <ExpenseReportView /> : <ForbiddenState />;
}
