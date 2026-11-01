"use client";

import { ChevronDown, ChevronRight, WalletCards } from "lucide-react";
import { useId, useRef, useState, type ReactNode } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { Money } from "@/components/shared/formatted-values";
import { MonthRangeFilter } from "@/components/shared/month-range-filter";
import { PageHeader } from "@/components/shared/page-header";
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
import { currentMonthInBrasilia, formatYearMonth } from "@/lib/month";
import { monthPeriodLabel, monthRange, useMonthPeriodParams, type MonthPeriodValue } from "@/lib/month-period";
import { cn } from "@/lib/utils";

import { useEmployeePaymentSummary } from "../api/employee-payments";
import {
  buildPaymentSummary,
  type EmployeeSummary,
  type SummaryCell,
  type SummaryRow,
} from "../lib/employee-payment-summary";
import { EMPLOYEE_PAYMENT_KIND_LABELS, REMOVED_EMPLOYEE_LABEL, halfDaysText } from "../lib/employee-payments";
import { isForbidden } from "../lib/page-errors";
import { OPERATION_PATHS } from "../lib/paths";
import { EmployeePaymentsNav } from "./employee-payments-nav";
import { TextLink } from "@/components/shared/text-link";

export const DEFAULT_SUMMARY_MONTHS = "6m";

export const SUMMARY_TEXTS = {
  title: "Resumo dos pagamentos a funcionários",
  description: "Quanto cada funcionário custou por mês e o peso de cada tipo de pagamento.",
  byEmployee: "Por funcionário",
  byKind: "Por tipo",
  byEmployeeCaption: "Pagamentos por funcionário e mês",
  byKindCaption: "Pagamentos por tipo e mês",
  employee: "Funcionário",
  kind: "Tipo",
  total: "Total",
  monthTotal: "Total do mês",
  swipe: "Deslize a tabela para o lado para ver os outros meses.",
  note: "Só entram os pagamentos registrados, pelo mês a que se referem. Nada é calculado nem descontado.",
  emptyTitle: "Nenhum pagamento neste período",
  emptyText: "Nenhum pagamento foi registrado para estes meses. Escolha outro período.",
  noPayment: "sem pagamento",
};

const STICKY = "sticky left-0 z-10 bg-background";

function monthListPath(month: string): string {
  return `${OPERATION_PATHS.employeePayments}?periodo=personalizado&mes_de=${month}&mes_ate=${month}`;
}

function employeeListPath(employeeId: string, from: string, to: string): string {
  return `${OPERATION_PATHS.employeePayments}?periodo=personalizado&mes_de=${from}&mes_ate=${to}&funcionario=${employeeId}`;
}

function CellValue({ cell }: { cell: SummaryCell }) {
  if (cell.amount === 0) {
    return (
      <span className="text-muted-foreground">
        <span aria-hidden="true">—</span>
        <span className="sr-only">{SUMMARY_TEXTS.noPayment}</span>
      </span>
    );
  }
  return (
    <span className="inline-flex flex-col items-end">
      <Money value={cell.amount} />
      {cell.halfDays > 0 ? <span className="text-muted-foreground">{halfDaysText(cell.halfDays)}</span> : null}
    </span>
  );
}

function ValueCells({ row, strong = false }: { row: SummaryRow; strong?: boolean }) {
  return (
    <>
      {row.cells.map((cell, index) => (
        <TableCell key={index} className={cn("px-3 text-right tabular-nums", strong && "font-semibold")}>
          <CellValue cell={cell} />
        </TableCell>
      ))}
      <TableCell className="px-3 text-right font-semibold tabular-nums">
        <CellValue cell={row.total} />
      </TableCell>
    </>
  );
}

function SummaryTable({
  heading,
  caption,
  firstHeader,
  months,
  footer,
  children,
}: {
  heading: string;
  caption: string;
  firstHeader: string;
  months: readonly string[];
  footer: SummaryRow;
  children: ReactNode;
}) {
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <h2 id={headingId} className="text-lg font-semibold">
        {heading}
      </h2>
      <div className="rounded-lg border [&_[data-slot=table-container]]:pb-2">
        <Table>
          <caption className="sr-only">{caption}</caption>
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead scope="col" className={cn(STICKY, "bg-muted px-3")}>
                {firstHeader}
              </TableHead>
              {months.map((month) => (
                <TableHead key={month} scope="col" className="bg-muted px-3 text-right tabular-nums">
                  <TextLink href={monthListPath(month)}>{formatYearMonth(month)}</TextLink>
                </TableHead>
              ))}
              <TableHead scope="col" className="bg-muted px-3 text-right">
                {SUMMARY_TEXTS.total}
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>{children}</TableBody>
          <TableFooter>
            <TableRow className="hover:bg-transparent">
              <TableHead scope="row" className={cn(STICKY, "bg-muted px-3 font-semibold")}>
                {SUMMARY_TEXTS.monthTotal}
              </TableHead>
              <ValueCells row={footer} strong />
            </TableRow>
          </TableFooter>
        </Table>
      </div>
    </section>
  );
}

function EmployeeRows({
  employee,
  from,
  to,
}: {
  employee: EmployeeSummary;
  from: string;
  to: string;
}) {
  const [open, setOpen] = useState(false);
  const name = employee.employeeName ?? REMOVED_EMPLOYEE_LABEL;
  return (
    <>
      <TableRow>
        <TableHead scope="row" className={cn(STICKY, "px-1 font-normal whitespace-normal")}>
          <span className="flex items-center gap-1">
            <Button
              type="button"
              variant="ghost"
              size="icon"
              className="size-11 shrink-0 md:size-9"
              aria-expanded={open}
              aria-label={`${open ? "Ocultar" : "Mostrar"} os tipos de ${name}`}
              onClick={() => setOpen((value) => !value)}
            >
              {open ? <ChevronDown aria-hidden="true" /> : <ChevronRight aria-hidden="true" />}
            </Button>
            <TextLink href={employeeListPath(employee.employeeId, from, to)}>{name}</TextLink>
          </span>
        </TableHead>
        <ValueCells row={employee} />
      </TableRow>
      {open
        ? employee.kinds.map((row) => (
            <TableRow key={row.kind} className="text-muted-foreground">
              <TableHead scope="row" className={cn(STICKY, "pl-14 font-normal")}>
                {EMPLOYEE_PAYMENT_KIND_LABELS[row.kind]}
              </TableHead>
              <ValueCells row={row} />
            </TableRow>
          ))
        : null}
    </>
  );
}

function SummaryReport() {
  const periodRef = useRef<HTMLDivElement>(null);
  const months = useMonthPeriodParams({ defaultPreset: DEFAULT_SUMMARY_MONTHS });
  const [currentMonth] = useState(() => currentMonthInBrasilia());
  const [announceFor, setAnnounceFor] = useState<string | null>(null);
  const range = monthRange(months.value, currentMonth);
  const from = range.start ?? currentMonth;
  const to = range.end ?? currentMonth;
  const summary = useEmployeePaymentSummary({ from_month: from, to_month: to });

  if (isForbidden(summary.error)) return <ForbiddenState />;

  const changeMonths = (next: MonthPeriodValue) => {
    months.setValue(next);
    setAnnounceFor(monthPeriodLabel(next));
  };

  const openPeriod = () => {
    const button = periodRef.current?.querySelector("button");
    button?.focus();
    button?.click();
  };

  const busy = summary.isFetching && summary.data !== undefined;
  const status = announceFor && !summary.isFetching && summary.data ? `Resumo atualizado para ${announceFor}` : "";

  let content: ReactNode;
  if (summary.isPending && !summary.data) {
    content = (
      <div className="flex flex-col gap-8">
        <LoadingState rows={4} mobileRows={4} />
        <LoadingState rows={4} mobileRows={4} />
      </div>
    );
  } else if (!summary.data) {
    content = <ErrorAlert message={errorMessage(summary.error)} onRetry={() => void summary.refetch()} />;
  } else if (summary.data.length === 0) {
    content = (
      <div className="rounded-lg border">
        <EmptyState
          icon={WalletCards}
          title={SUMMARY_TEXTS.emptyTitle}
          description={SUMMARY_TEXTS.emptyText}
          action={
            <Button type="button" variant="outline" onClick={openPeriod}>
              Mudar o período
            </Button>
          }
        />
      </div>
    );
  } else {
    const built = buildPaymentSummary(summary.data, from, to);
    content = (
      <div aria-busy={busy || undefined} className={cn("flex flex-col gap-8", busy && "opacity-60")}>
        <p className="text-sm text-muted-foreground md:hidden">{SUMMARY_TEXTS.swipe}</p>
        <SummaryTable
          heading={SUMMARY_TEXTS.byEmployee}
          caption={SUMMARY_TEXTS.byEmployeeCaption}
          firstHeader={SUMMARY_TEXTS.employee}
          months={built.months}
          footer={built.monthTotals}
        >
          {built.employees.map((employee) => (
            <EmployeeRows key={employee.employeeId} employee={employee} from={from} to={to} />
          ))}
        </SummaryTable>
        <SummaryTable
          heading={SUMMARY_TEXTS.byKind}
          caption={SUMMARY_TEXTS.byKindCaption}
          firstHeader={SUMMARY_TEXTS.kind}
          months={built.months}
          footer={built.monthTotals}
        >
          {built.kinds.map((row) => (
            <TableRow key={row.kind}>
              <TableHead scope="row" className={cn(STICKY, "px-3 font-normal")}>
                {EMPLOYEE_PAYMENT_KIND_LABELS[row.kind]}
              </TableHead>
              <ValueCells row={row} />
            </TableRow>
          ))}
        </SummaryTable>
        <p className="max-w-prose text-sm text-muted-foreground">{SUMMARY_TEXTS.note}</p>
      </div>
    );
  }

  return (
    <div className="flex flex-col">
      <PageHeader title={SUMMARY_TEXTS.title} description={SUMMARY_TEXTS.description} />
      <EmployeePaymentsNav />
      <p role="status" className="sr-only">
        {status}
      </p>
      <div ref={periodRef} className="mb-6">
        <FilterBar<{ months: MonthPeriodValue }>
          values={{ months: months.value }}
          onChange={(next) => changeMonths(next.months)}
          renderFilters={(draft, change) => (
            <FilterField kind="period">
              <MonthRangeFilter value={draft.months} onChange={(next) => change({ months: next })} />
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

export function EmployeePaymentsSummaryPage() {
  const canRead = useCan("employee_payment:read");
  return canRead ? <SummaryReport /> : <ForbiddenState />;
}
