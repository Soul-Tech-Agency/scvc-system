"use client";

import Link from "next/link";
import { useId, type ReactNode } from "react";

import { Money } from "@/components/shared/formatted-values";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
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
import { formatMoney } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import type { ExpenseReport } from "../api/expense-report";
import { formatChangePercent, formatShare, formatSignedMoney, type DateRange } from "../lib/expense-report";
import { FINANCE_PATHS, OPERATION_PATHS } from "../lib/paths";
import { NoPersonnelLine, PERSONNEL_NAME, type ComparisonNames } from "./expense-summary";

export const CATEGORY_TABLE_HEADING = "Gastos por categoria";
export const PERSONNEL_HELPER = "Pagamentos a funcionários e folha, sem nomes.";
export const REMOVED_MARK = "(removida)";
export const AMOUNTS_EXPLANATION =
  "Pago: o que saiu no período, com juros, multa e desconto, mais os lançamentos manuais. Venceu: as parcelas com data no período, pagas ou não.";

type Amounts = { paid: number; due: number; previous_paid: number; year_before_paid: number; offset_paid: number };

type Row = Amounts & {
  key: string;
  name: string;
  removed: boolean;
  categoryId: string | null;
};

export function rowsOf(report: ExpenseReport): Row[] {
  const rows: Row[] = report.categories.map((line) => ({
    ...line,
    key: line.category_id,
    name: line.category_name,
    categoryId: line.category_id,
  }));
  if (report.personnel) {
    rows.push({ ...report.personnel, key: "personnel", name: PERSONNEL_NAME, removed: false, categoryId: null });
  }
  return rows.sort((a, b) => b.paid - a.paid || a.name.localeCompare(b.name, "pt-BR"));
}

function rangeQuery(range: DateRange): string {
  return `periodo=personalizado&de=${range.from}&ate=${range.to}`;
}

export function paidLink(categoryId: string, range: DateRange): string {
  return `${FINANCE_PATHS.transactions}?categoria=${categoryId}&sentido=out&${rangeQuery(range)}`;
}

export function dueLink(categoryId: string, range: DateRange): string {
  return `${FINANCE_PATHS.payables}?categoria=${categoryId}&${rangeQuery(range)}`;
}

export function offsetNote(cents: number): string {
  return `Permutas não aparecem no extrato: ${formatMoney(cents)}.`;
}

function RowName({ row, range }: { row: Row; range: DateRange }) {
  const canTransactions = useCan("transaction:read");
  const canTitles = useCan("title:read");
  const canEmployeePayments = useCan("employee_payment:read");

  if (row.categoryId === null) {
    const name = canEmployeePayments ? (
      <Link href={OPERATION_PATHS.employeePayments} className="font-medium underline-offset-4 hover:underline">
        {row.name}
      </Link>
    ) : (
      <span className="font-medium">{row.name}</span>
    );
    return (
      <span className="flex flex-col">
        {name}
        <span className="text-sm text-muted-foreground">{PERSONNEL_HELPER}</span>
      </span>
    );
  }

  const removed = row.removed ? <span className="text-muted-foreground"> {REMOVED_MARK}</span> : null;
  if (!canTransactions && !canTitles) {
    return (
      <span className="wrap-anywhere">
        {row.name}
        {removed}
      </span>
    );
  }
  return (
    <span className="wrap-anywhere">
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button
            type="button"
            variant="link"
            className="h-auto p-0 text-left whitespace-normal wrap-anywhere text-foreground"
            aria-label={`Ver o que compõe ${row.name}`}
          >
            {row.name}
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" className="w-72">
          {canTransactions ? (
            <DropdownMenuItem asChild>
              <Link href={paidLink(row.categoryId, range)}>Ver pagamentos no período</Link>
            </DropdownMenuItem>
          ) : null}
          {canTransactions && row.offset_paid > 0 ? (
            <DropdownMenuLabel className="font-normal text-muted-foreground">
              {offsetNote(row.offset_paid)}
            </DropdownMenuLabel>
          ) : null}
          {canTitles ? (
            <DropdownMenuItem asChild>
              <Link href={dueLink(row.categoryId, range)}>Ver contas com vencimento no período</Link>
            </DropdownMenuItem>
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
      {removed}
    </span>
  );
}

export function Comparison({ current, base }: { current: number; base: number }) {
  return (
    <span className="flex flex-col items-end">
      <span className="tabular-nums">{formatSignedMoney(current - base)}</span>
      <span className="text-sm text-muted-foreground tabular-nums">
        {`${formatChangePercent(current, base)} · antes ${formatMoney(base)}`}
      </span>
    </span>
  );
}

function ListRow({
  heading,
  pairs,
  className,
}: {
  heading: ReactNode;
  pairs: { label: string; value: ReactNode }[];
  className?: string;
}) {
  return (
    <li className={cn("flex flex-col gap-2 p-3", className)}>
      <div>{heading}</div>
      <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
        {pairs.map((pair) => (
          <div key={pair.label} className="contents">
            <dt>{pair.label}</dt>
            <dd className="text-right">{pair.value}</dd>
          </div>
        ))}
      </dl>
    </li>
  );
}

export function ExpenseCategoryTable({
  report,
  names,
  periodName,
  isPhone,
}: {
  report: ExpenseReport;
  names: ComparisonNames;
  periodName: string;
  isPhone: boolean;
}) {
  const headingId = useId();
  const rows = rowsOf(report);
  const { total } = report;
  const hasPersonnel = report.personnel !== null;
  const totalLabel = hasPersonnel ? "Total" : "Total sem pessoal";
  const range = report.period;
  const caption = `${CATEGORY_TABLE_HEADING} em ${periodName}`;
  const yearBefore = names.yearBeforeHeader;

  const pairsOf = (amounts: Amounts, share: string) => [
    { label: "Pago", value: <Money value={amounts.paid} /> },
    { label: "% do total", value: share },
    { label: names.previousHeader, value: <Comparison current={amounts.paid} base={amounts.previous_paid} /> },
    ...(yearBefore
      ? [{ label: yearBefore, value: <Comparison current={amounts.paid} base={amounts.year_before_paid} /> }]
      : []),
    { label: "Venceu", value: <Money value={amounts.due} /> },
  ];

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <h2 id={headingId} className="text-lg font-semibold">
        {CATEGORY_TABLE_HEADING}
      </h2>
      {hasPersonnel ? null : <NoPersonnelLine />}
      {isPhone ? (
        <ul aria-label={caption} className="divide-y rounded-lg border">
          {rows.map((row) => (
            <ListRow
              key={row.key}
              heading={<RowName row={row} range={range} />}
              pairs={pairsOf(row, formatShare(row.paid, total.paid))}
            />
          ))}
          <ListRow
            className="bg-muted/50 font-medium"
            heading={<span className="font-semibold">{totalLabel}</span>}
            pairs={pairsOf(total, "100%")}
          />
        </ul>
      ) : (
        <div className="rounded-lg border">
          <Table>
            <caption className="sr-only">{caption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="rounded-tl-lg bg-muted px-3">
                  Categoria
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right whitespace-normal">
                  Pago no período
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right whitespace-normal">
                  % do total
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right whitespace-normal">
                  {names.previousHeader}
                  {yearBefore ? <span className="block lg:hidden">{yearBefore}</span> : null}
                </TableHead>
                {yearBefore ? (
                  <TableHead scope="col" className="hidden bg-muted px-3 text-right whitespace-normal lg:table-cell">
                    {yearBefore}
                  </TableHead>
                ) : null}
                <TableHead scope="col" className="rounded-tr-lg bg-muted px-3 text-right whitespace-normal">
                  Venceu no período
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map((row) => (
                <AmountRow key={row.key} amounts={row} total={total.paid} yearBefore={Boolean(yearBefore)}>
                  <RowName row={row} range={range} />
                </AmountRow>
              ))}
            </TableBody>
            <TableFooter>
              <AmountRow amounts={total} total={total.paid} yearBefore={Boolean(yearBefore)} isTotal>
                {totalLabel}
              </AmountRow>
            </TableFooter>
          </Table>
        </div>
      )}
      <p className="max-w-prose text-sm text-muted-foreground">{AMOUNTS_EXPLANATION}</p>
    </section>
  );
}

function AmountRow({
  amounts,
  total,
  yearBefore,
  isTotal = false,
  children,
}: {
  amounts: Amounts;
  total: number;
  yearBefore: boolean;
  isTotal?: boolean;
  children: ReactNode;
}) {
  const cell = cn("px-3 align-top text-right tabular-nums", isTotal && "font-semibold");
  return (
    <TableRow className={cn(isTotal && "hover:bg-transparent")}>
      <TableHead
        scope="row"
        className={cn("h-auto px-3 py-2 align-top whitespace-normal", isTotal ? "font-semibold" : "font-normal")}
      >
        {children}
      </TableHead>
      <TableCell className={cell}>
        <Money value={amounts.paid} />
      </TableCell>
      <TableCell className={cell}>{isTotal ? "100%" : formatShare(amounts.paid, total)}</TableCell>
      <TableCell className={cell}>
        <span className="flex flex-col items-end gap-2">
          <Comparison current={amounts.paid} base={amounts.previous_paid} />
          {yearBefore ? (
            <span className="lg:hidden">
              <Comparison current={amounts.paid} base={amounts.year_before_paid} />
            </span>
          ) : null}
        </span>
      </TableCell>
      {yearBefore ? (
        <TableCell className={cn(cell, "hidden lg:table-cell")}>
          <Comparison current={amounts.paid} base={amounts.year_before_paid} />
        </TableCell>
      ) : null}
      <TableCell className={cell}>
        <Money value={amounts.due} />
      </TableCell>
    </TableRow>
  );
}
