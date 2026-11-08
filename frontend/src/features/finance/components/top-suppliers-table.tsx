"use client";

import Link from "next/link";
import { useId, type ReactNode } from "react";

import { Money } from "@/components/shared/formatted-values";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";

import type { ExpenseReport } from "../api/expense-report";
import { formatShare, type DateRange } from "../lib/expense-report";
import { FINANCE_PATHS } from "../lib/paths";
import { Comparison } from "./expense-category-table";
import { NoPermissionLine } from "./expense-summary";

export const SUPPLIERS_HEADING = "Maiores fornecedores";
export const NO_SUPPLIERS_PERMISSION = "Fornecedores: sem permissão para ver as contas a pagar.";
export const REMOVED_PARTNER = "Parceiro removido";
export const NO_PAYEE = "Sem favorecido";

type SupplierRow = { key: string; name: ReactNode; paid: number; previous_paid: number };

export function supplierDueLink(partnerId: string, range: DateRange): string {
  return `${FINANCE_PATHS.payables}?parceiro=${partnerId}&periodo=personalizado&de=${range.from}&ate=${range.to}`;
}

export function othersLabel(count: number): string {
  return `Outros (${count} ${count === 1 ? "fornecedor" : "fornecedores"})`;
}

function SupplierName({ id, name, range }: { id: string; name: string | null; range: DateRange }) {
  const canPartner = useCan("partner:read");
  const canTitles = useCan("title:read");
  const label = name ?? REMOVED_PARTNER;
  if (name === null) return <span className="text-muted-foreground">{label}</span>;
  if (!canPartner && !canTitles) return <span className="wrap-anywhere">{label}</span>;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          type="button"
          variant="link"
          className="h-auto p-0 text-left whitespace-normal wrap-anywhere text-foreground"
          aria-label={`Ver o que compõe ${label}`}
        >
          {label}
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="w-72">
        {canPartner ? (
          <DropdownMenuItem asChild>
            <Link href={`/parceiros/${id}`}>Ver o parceiro</Link>
          </DropdownMenuItem>
        ) : null}
        {canTitles ? (
          <DropdownMenuItem asChild>
            <Link href={supplierDueLink(id, range)}>Ver contas com vencimento no período</Link>
          </DropdownMenuItem>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

export function TopSuppliersTable({
  report,
  previousHeader,
  periodName,
  isPhone,
}: {
  report: ExpenseReport;
  previousHeader: string;
  periodName: string;
  isPhone: boolean;
}) {
  const headingId = useId();
  const { suppliers, total, period } = report;
  const caption = `${SUPPLIERS_HEADING} em ${periodName}`;

  let content: ReactNode;
  if (suppliers === null) {
    content = <NoPermissionLine text={NO_SUPPLIERS_PERMISSION} />;
  } else {
    const rows: SupplierRow[] = suppliers.top.map((line) => ({
      key: line.payee_id,
      name: <SupplierName id={line.payee_id} name={line.payee_name} range={period} />,
      paid: line.paid,
      previous_paid: line.previous_paid,
    }));
    if (suppliers.none) rows.push({ key: "none", name: NO_PAYEE, ...suppliers.none });
    if (suppliers.others) {
      const label = othersLabel(suppliers.others.count);
      rows.push({ key: "others", name: label, ...suppliers.others });
    }
    if (rows.length === 0) {
      content = <p className="text-sm text-muted-foreground">Nenhum pagamento a fornecedor neste período.</p>;
    } else if (isPhone) {
      content = (
        <ul aria-label={caption} className="divide-y rounded-lg border">
          {rows.map((row) => (
            <li key={row.key} className="flex flex-col gap-2 p-3">
              <div>{row.name}</div>
              <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
                <dt>Pago</dt>
                <dd className="text-right">
                  <Money value={row.paid} />
                </dd>
                <dt>% do total</dt>
                <dd className="text-right">{formatShare(row.paid, total.paid)}</dd>
                <dt>{previousHeader}</dt>
                <dd className="text-right">
                  <Comparison current={row.paid} base={row.previous_paid} />
                </dd>
              </dl>
            </li>
          ))}
        </ul>
      );
    } else {
      content = (
        <div className="rounded-lg border">
          <Table>
            <caption className="sr-only">{caption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="rounded-tl-lg bg-muted px-3">
                  Fornecedor
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  Pago no período
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  % do total
                </TableHead>
                <TableHead scope="col" className="rounded-tr-lg bg-muted px-3 text-right whitespace-normal">
                  {previousHeader}
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map((row) => (
                <TableRow key={row.key}>
                  <TableHead scope="row" className="h-auto px-3 py-2 align-top font-normal whitespace-normal">
                    {row.name}
                  </TableHead>
                  <TableCell className="px-3 align-top text-right tabular-nums">
                    <Money value={row.paid} />
                  </TableCell>
                  <TableCell className="px-3 align-top text-right tabular-nums">
                    {formatShare(row.paid, total.paid)}
                  </TableCell>
                  <TableCell className="px-3 align-top text-right">
                    <Comparison current={row.paid} base={row.previous_paid} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      );
    }
  }

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <h2 id={headingId} className="text-lg font-semibold">
        {SUPPLIERS_HEADING}
      </h2>
      {content}
    </section>
  );
}
