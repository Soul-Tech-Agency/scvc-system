"use client";

import { Printer } from "lucide-react";
import Link from "next/link";
import { useCallback, useEffect, useState } from "react";
import { flushSync } from "react-dom";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useMe } from "@/lib/account/queries";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatDateTimeText } from "@/lib/formatters";
import { todayInBrasilia } from "@/lib/period";

import { useExpenseReport } from "../api/expense-report";
import { expensePeriodLabel, expensePeriodQuery, expensePeriodRange } from "../lib/expense-report";
import { isForbidden } from "../lib/page-errors";
import { FINANCE_PATHS } from "../lib/paths";
import { useExpensePeriod } from "../lib/use-expense-period";
import { comparisonNames, EXPENSE_REPORT_TEXTS } from "./expense-report-page";
import { ExpenseReportPaper, PRINT_CSS } from "./expense-report-paper";

export const PRINT_TEXTS = {
  title: "Relatório de gastos para impressão",
  help: "Na janela de impressão, escolha papel A4 e desmarque «Cabeçalhos e rodapés». Para gerar o PDF, escolha «Salvar como PDF» como impressora.",
  print: "Imprimir",
  loading: "Carregando…",
  back: "Voltar ao relatório",
};

export function printTabTitle(companyName: string | undefined, periodName: string): string {
  return [EXPENSE_REPORT_TEXTS.title, companyName, periodName].filter(Boolean).join(" – ");
}

function nowText(): string {
  return formatDateTimeText(new Date().toISOString());
}

function PrintView() {
  const active = useActiveCompany();
  const me = useMe();
  const [today] = useState(() => todayInBrasilia());
  const [generatedAt, setGeneratedAt] = useState(nowText);
  const stamp = useCallback(() => flushSync(() => setGeneratedAt(nowText())), []);

  useEffect(() => {
    window.addEventListener("beforeprint", stamp);
    return () => window.removeEventListener("beforeprint", stamp);
  }, [stamp]);
  const { period } = useExpensePeriod(today);
  const range = expensePeriodRange(period);
  const report = useExpenseReport(range);

  if (isForbidden(report.error)) return <ForbiddenState />;

  const periodName = expensePeriodLabel(period);
  const backHref = `${FINANCE_PATHS.expenseReport}?${expensePeriodQuery(period)}`;
  const data = report.data;
  const ready = data !== undefined && !report.isFetching && !me.isPending;
  const companyName = active?.company.name ?? "";

  return (
    <div className="flex flex-col gap-4">
      <style>{PRINT_CSS}</style>
      <DocumentTitle title={printTabTitle(active?.company.name, periodName)} />
      <PageHeader
        title={PRINT_TEXTS.title}
        breadcrumb={<PageBreadcrumb trail={[{ label: EXPENSE_REPORT_TEXTS.title, href: backHref }]} current="Imprimir" />}
        description={PRINT_TEXTS.help}
        actions={
          <div className="flex w-full flex-col gap-2 sm:w-auto sm:flex-row">
            <Button type="button" className="max-sm:h-11" disabled={!ready} onClick={() => window.print()}>
              <Printer aria-hidden="true" data-icon="inline-start" />
              {report.isPending || me.isPending ? PRINT_TEXTS.loading : PRINT_TEXTS.print}
            </Button>
            <Button asChild variant="outline" className="max-sm:h-11">
              <Link href={backHref}>{PRINT_TEXTS.back}</Link>
            </Button>
          </div>
        }
      />
      {data ? (
        <ExpenseReportPaper
          report={data}
          names={comparisonNames(data)}
          context={{
            companyName,
            companyDocument: active?.company.document ?? null,
            periodName,
            inProgress: range.to >= today,
            generatedAt,
            memberName: me.data?.name ?? null,
          }}
        />
      ) : report.error ? (
        <ErrorAlert message={errorMessage(report.error)} onRetry={() => void report.refetch()} />
      ) : (
        <div role="status" aria-busy="true" className="mx-auto flex w-full max-w-[180mm] flex-col gap-2 border p-6">
          <span className="sr-only">{PRINT_TEXTS.loading}</span>
          <Skeleton className="h-5 w-64" />
          <Skeleton className="h-9 w-48" />
          {Array.from({ length: 10 }, (_, index) => (
            <Skeleton key={index} className="h-4" />
          ))}
        </div>
      )}
    </div>
  );
}

export function ExpenseReportPrintPage() {
  const canRead = useCan("finance_report:read");
  return canRead ? <PrintView /> : <ForbiddenState />;
}
