import type { ReactNode } from "react";

import { documentTypeLabel, formatDocument } from "@/lib/formatters";

import type { ExpenseReport } from "../api/expense-report";
import { formatAmount, formatChangePercent, formatShare, formatSignedAmount } from "../lib/expense-report";
import {
  AMOUNTS_EXPLANATION,
  CATEGORY_TABLE_HEADING,
  PERSONNEL_HELPER,
  REMOVED_MARK,
  rowsOf,
} from "./expense-category-table";
import { ComparedUntil, ExpenseSummary, NoPermissionLine, type ComparisonNames } from "./expense-summary";
import {
  NO_PAYEE,
  NO_SUPPLIERS_PERMISSION,
  othersLabel,
  REMOVED_PARTNER,
  SUPPLIERS_HEADING,
} from "./top-suppliers-table";

export const PAPER_CLASS = "expense-report-paper";
const FRAME_CLASS = "expense-report-frame";
const SCROLL_CLASS = "expense-report-scroll";
export const PAID_BASIS = "Valores pagos";
export const IN_PROGRESS_MARK = "(em andamento)";

export const PRINT_CSS = `@page { size: A4 portrait; margin: 15mm; @bottom-right { content: "Página " counter(page) " de " counter(pages); font-size: 9pt; } }
@media print {
  body * { visibility: hidden; }
  .${PAPER_CLASS}, .${PAPER_CLASS} * { visibility: visible; }
  .${PAPER_CLASS} { position: absolute; inset: 0 auto auto 0; width: 100%; max-width: none; border: 0; padding: 0; font-size: 10pt; color-scheme: light; }
  .${PAPER_CLASS} .${FRAME_CLASS} { table-layout: auto; }
  .${PAPER_CLASS} .${SCROLL_CLASS} { overflow: visible; }
  .${PAPER_CLASS} tr { break-inside: avoid; }
  .${PAPER_CLASS} thead { display: table-header-group; }
  .${PAPER_CLASS} .${FRAME_CLASS} > tfoot { display: table-footer-group; }
  .${PAPER_CLASS} .${FRAME_CLASS} table tfoot { display: table-row-group; }
  .${PAPER_CLASS} [data-testid="expense-bar"] { print-color-adjust: exact; -webkit-print-color-adjust: exact; }
}`;

export type PaperContext = {
  companyName: string;
  companyDocument: string | null;
  periodName: string;
  inProgress: boolean;
  generatedAt: string;
  memberName: string | null;
};

export function runningHeader({ periodName, inProgress }: Pick<PaperContext, "periodName" | "inProgress">): string {
  return `Relatório de gastos · ${periodName}${inProgress ? ` ${IN_PROGRESS_MARK}` : ""} · ${PAID_BASIS}`;
}

export function runningFooter({ generatedAt, memberName }: Pick<PaperContext, "generatedAt" | "memberName">): string {
  return `Gerado em ${generatedAt}${memberName ? ` por ${memberName}` : ""}`;
}

function comparisonText(current: number, base: number): string {
  return `${formatSignedAmount(current - base)} ${formatChangePercent(current, base)}`;
}

const HEAD = "border-b py-1 pr-2 text-right font-semibold align-bottom";
const NAME_HEAD = "border-b py-1 pr-2 text-left font-semibold align-bottom";
const CELL = "py-1 pr-2 text-right tabular-nums align-top";

function CategoryPrintTable({ report, names, periodName }: { report: ExpenseReport; names: ComparisonNames; periodName: string }) {
  const rows = rowsOf(report);
  const { total } = report;
  const yearBefore = names.yearBeforeHeader;
  const totalLabel = report.personnel ? "Total" : "Total sem pessoal";
  return (
    <table className="w-full border-collapse text-[9pt]">
      <caption className="sr-only">{`${CATEGORY_TABLE_HEADING} em ${periodName}`}</caption>
      <thead>
        <tr>
          <th scope="col" className={NAME_HEAD}>
            Categoria
          </th>
          <th scope="col" className={HEAD}>
            Pago (R$)
          </th>
          <th scope="col" className={HEAD}>
            %
          </th>
          <th scope="col" className={HEAD}>
            {names.previousHeader}
          </th>
          {yearBefore ? (
            <th scope="col" className={HEAD}>
              {yearBefore}
            </th>
          ) : null}
          <th scope="col" className={HEAD}>
            Venceu (R$)
          </th>
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={row.key} className="border-b">
            <th scope="row" className="py-1 pr-2 text-left font-normal align-top">
              {row.name}
              {row.removed ? ` ${REMOVED_MARK}` : null}
              {row.categoryId === null ? <span className="block text-muted-foreground">{PERSONNEL_HELPER}</span> : null}
            </th>
            <td className={CELL}>{formatAmount(row.paid)}</td>
            <td className={CELL}>{formatShare(row.paid, total.paid)}</td>
            <td className={CELL}>{comparisonText(row.paid, row.previous_paid)}</td>
            {yearBefore ? <td className={CELL}>{comparisonText(row.paid, row.year_before_paid)}</td> : null}
            <td className={CELL}>{formatAmount(row.due)}</td>
          </tr>
        ))}
      </tbody>
      <tfoot className="break-before-avoid">
        <tr className="font-semibold">
          <th scope="row" className="py-1 pr-2 text-left">
            {totalLabel}
          </th>
          <td className={CELL}>{formatAmount(total.paid)}</td>
          <td className={CELL}>100%</td>
          <td className={CELL}>{comparisonText(total.paid, total.previous_paid)}</td>
          {yearBefore ? <td className={CELL}>{comparisonText(total.paid, total.year_before_paid)}</td> : null}
          <td className={CELL}>{formatAmount(total.due)}</td>
        </tr>
      </tfoot>
    </table>
  );
}

function SupplierPrintTable({ report, names, periodName }: { report: ExpenseReport; names: ComparisonNames; periodName: string }) {
  const { suppliers, total } = report;
  if (suppliers === null) return <NoPermissionLine text={NO_SUPPLIERS_PERMISSION} variant="print" />;
  const rows: { key: string; name: string; paid: number; previous_paid: number }[] = suppliers.top.map((line) => ({
    key: line.payee_id,
    name: line.payee_name ?? REMOVED_PARTNER,
    paid: line.paid,
    previous_paid: line.previous_paid,
  }));
  if (suppliers.none) rows.push({ key: "none", name: NO_PAYEE, ...suppliers.none });
  if (suppliers.others) rows.push({ key: "others", name: othersLabel(suppliers.others.count), ...suppliers.others });
  return (
    <table className="w-full border-collapse text-[9pt]">
      <caption className="sr-only">{`${SUPPLIERS_HEADING} em ${periodName}`}</caption>
      <thead>
        <tr>
          <th scope="col" className={NAME_HEAD}>
            Fornecedor
          </th>
          <th scope="col" className={HEAD}>
            Pago (R$)
          </th>
          <th scope="col" className={HEAD}>
            %
          </th>
          <th scope="col" className={HEAD}>
            {names.previousHeader}
          </th>
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={row.key} className="border-b">
            <th scope="row" className="py-1 pr-2 text-left font-normal align-top">
              {row.name}
            </th>
            <td className={CELL}>{formatAmount(row.paid)}</td>
            <td className={CELL}>{formatShare(row.paid, total.paid)}</td>
            <td className={CELL}>{comparisonText(row.paid, row.previous_paid)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function ScreenScroll({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div role="region" aria-label={label} tabIndex={0} className={`${SCROLL_CLASS} max-w-full overflow-x-auto`}>
      {children}
    </div>
  );
}

function Section({ heading, children }: { heading: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-2">
      <h3 className="font-semibold">{heading}</h3>
      {children}
    </section>
  );
}

export function ExpenseReportPaper({
  report,
  names,
  context,
}: {
  report: ExpenseReport;
  names: ComparisonNames;
  context: PaperContext;
}) {
  const document = context.companyDocument
    ? ` · ${documentTypeLabel(context.companyDocument)} ${formatDocument(context.companyDocument)}`
    : "";
  return (
    <article
      aria-label={`Relatório de gastos de ${context.periodName}`}
      className={`${PAPER_CLASS} mx-auto w-full max-w-[180mm] border bg-background p-6 text-sm text-foreground`}
    >
      <table role="presentation" className={`${FRAME_CLASS} w-full table-fixed border-collapse`}>
        <thead>
          <tr>
            <td className="border-b pb-2">
              <p className="font-semibold">{`${context.companyName}${document}`}</p>
              <p>{runningHeader(context)}</p>
            </td>
          </tr>
        </thead>
        <tfoot>
          <tr>
            <td className="border-t pt-2 text-[9pt]">{runningFooter(context)}</td>
          </tr>
        </tfoot>
        <tbody>
          <tr>
            <td className="py-4">
              <div className="break-inside-avoid">
                <h2 className="sr-only">Resumo</h2>
                <ExpenseSummary report={report} periodName={context.periodName} names={names} variant="print" />
              </div>
              <div className="mt-8 flex flex-col gap-6 break-before-page">
                <Section heading={CATEGORY_TABLE_HEADING}>
                  {report.compared_until ? <ComparedUntil date={report.compared_until} variant="print" /> : null}
                  <ScreenScroll label={CATEGORY_TABLE_HEADING}>
                    <CategoryPrintTable report={report} names={names} periodName={context.periodName} />
                  </ScreenScroll>
                  <p className="break-inside-avoid text-[9pt] text-muted-foreground">{AMOUNTS_EXPLANATION}</p>
                </Section>
                <Section heading={SUPPLIERS_HEADING}>
                  <ScreenScroll label={SUPPLIERS_HEADING}>
                    <SupplierPrintTable report={report} names={names} periodName={context.periodName} />
                  </ScreenScroll>
                </Section>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </article>
  );
}
