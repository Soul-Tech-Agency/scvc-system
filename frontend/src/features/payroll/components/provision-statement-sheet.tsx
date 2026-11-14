"use client";

import { ChevronDown } from "lucide-react";
import { useState, type RefObject } from "react";

import { ErrorState } from "@/components/shared/error-state";
import { LoadingState } from "@/components/shared/loading-state";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { addMonths } from "@/lib/month";
import { useMediaQuery } from "@/lib/use-media-query";

import { useProvisionStatement, type StatementRow } from "../api/provisions";
import { competenceDate, formatCompetence, monthOf } from "../lib/competence";
import type { RunType } from "../api/types";
import { RUN_TYPE_LABELS } from "../lib/labels";
import { BalanceMoney, SignedMoney } from "./provision-parts";

const PAGE_MONTHS = 12;

export const STATEMENT_TEXTS = {
  title: (name: string) => `Provisões de ${name}`,
  unnamed: "Provisões do funcionário",
  description: "Extrato das provisões de férias e de 13º salário, mês a mês.",
  vacation: "Férias",
  thirteenth: "13º salário",
  vacationCaption: "Extrato da provisão de férias",
  thirteenthCaption: "Extrato da provisão de 13º salário",
  balance: "Saldo",
  columns: { month: "Mês", movement: "Movimento", principal: "Principal", charges: "Encargos", balance: "Saldo" },
  opening: "Saldo inicial",
  vacationAccrual: "Provisão do mês (1/12 + 1/3)",
  thirteenthAccrual: "Provisão do mês (1/12)",
  consumption: (runType: string, month: string, version: number | null) =>
    `Consumo: folha ${runType} de ${month}${version === null ? "" : ` (versão ${version})`}`,
  adjustment: (version: number | null) => `Ajuste do consumo${version === null ? "" : ` (versão ${version})`}`,
  reversal: (version: number | null) => `Estorno do consumo${version === null ? "" : ` (versão ${version})`}`,
  noMovement: "Nenhum movimento no período.",
  overpaid: "Pago além do provisionado.",
  earlier: "Ver anteriores",
  howTitle: "Como é calculado",
  how: "Férias: 1/12 do mês mais 1/3 de férias sobre isso, com os encargos do perfil. 13º: 1/12 do mês, com os encargos do perfil.",
};

type Part = "vacation" | "thirteenth";

function signed(row: StatementRow, value: number): number {
  if (value === 0) return 0;
  return row.kind === "opening" || row.kind === "accrual" ? value : -value;
}

function principalOf(row: StatementRow, part: Part): number {
  return signed(row, part === "vacation" ? row.amounts.vacation : row.amounts.thirteenth);
}

function chargesOf(row: StatementRow, part: Part): number {
  return signed(row, part === "vacation" ? row.amounts.vacation_charges : row.amounts.thirteenth_charges);
}

function balanceOf(row: StatementRow, part: Part): number {
  return part === "vacation"
    ? row.balance.vacation + row.balance.vacation_charges
    : row.balance.thirteenth + row.balance.thirteenth_charges;
}

function runTypeLabel(value: string | null): string {
  if (value === null) return "";
  const known = Object.keys(RUN_TYPE_LABELS).find((key): key is RunType => key === value);
  return known ? RUN_TYPE_LABELS[known] : value;
}

export function movementText(row: StatementRow, part: Part): string {
  switch (row.kind) {
    case "opening":
      return STATEMENT_TEXTS.opening;
    case "accrual":
      return part === "vacation" ? STATEMENT_TEXTS.vacationAccrual : STATEMENT_TEXTS.thirteenthAccrual;
    case "consumption":
      return STATEMENT_TEXTS.consumption(
        runTypeLabel(row.run_type),
        formatCompetence(row.competence),
        row.version,
      );
    case "consumption_adjustment":
      return STATEMENT_TEXTS.adjustment(row.version);
    case "consumption_reversal":
      return STATEMENT_TEXTS.reversal(row.version);
    default:
      return row.kind;
  }
}

export function newestFirst(rows: readonly StatementRow[]): StatementRow[] {
  return rows
    .map((row, index) => ({ row, index }))
    .sort((a, b) => (a.row.competence === b.row.competence ? b.index - a.index : a.row.competence < b.row.competence ? 1 : -1))
    .map(({ row }) => row);
}

function StatementTable({ rows, part }: { rows: readonly StatementRow[]; part: Part }) {
  const own = rows.filter((row) => principalOf(row, part) !== 0 || chargesOf(row, part) !== 0);
  const current = rows[0] ? balanceOf(rows[0], part) : 0;
  const title = part === "vacation" ? STATEMENT_TEXTS.vacation : STATEMENT_TEXTS.thirteenth;
  return (
    <section className="flex flex-col gap-2">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <h3 className="font-semibold">{title}</h3>
        <p className="text-sm">
          {STATEMENT_TEXTS.balance} <BalanceMoney value={current} />
        </p>
      </div>
      {own.length === 0 ? (
        <p className="text-sm text-muted-foreground">{STATEMENT_TEXTS.noMovement}</p>
      ) : (
        <Table>
          <TableCaption className="sr-only">
            {part === "vacation" ? STATEMENT_TEXTS.vacationCaption : STATEMENT_TEXTS.thirteenthCaption}
          </TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col">{STATEMENT_TEXTS.columns.month}</TableHead>
              <TableHead scope="col">{STATEMENT_TEXTS.columns.movement}</TableHead>
              <TableHead scope="col" className="text-right">
                {STATEMENT_TEXTS.columns.principal}
              </TableHead>
              <TableHead scope="col" className="text-right">
                {STATEMENT_TEXTS.columns.charges}
              </TableHead>
              <TableHead scope="col" className="text-right">
                {STATEMENT_TEXTS.columns.balance}
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {own.map((row, index) => (
              <TableRow key={`${row.competence}-${row.kind}-${row.version ?? 0}-${index}`}>
                <TableCell className="tabular-nums">{formatCompetence(row.competence)}</TableCell>
                <TableCell className="whitespace-normal">{movementText(row, part)}</TableCell>
                <TableCell className="text-right">
                  <SignedMoney value={principalOf(row, part)} />
                </TableCell>
                <TableCell className="text-right">
                  <SignedMoney value={chargesOf(row, part)} />
                </TableCell>
                <TableCell className="text-right">
                  <BalanceMoney value={balanceOf(row, part)} />
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
      {current < 0 ? <p className="text-sm text-destructive">{STATEMENT_TEXTS.overpaid}</p> : null}
    </section>
  );
}

function Statement({ employeeId, competence }: { employeeId: string; competence: string }) {
  const [months, setMonths] = useState(PAGE_MONTHS);
  const range = { from: competenceDate(addMonths(competence, -(months - 1))), to: competenceDate(competence) };
  const statement = useProvisionStatement(employeeId, range);

  if (statement.isPending && !statement.data) return <LoadingState rows={6} mobileRows={4} />;
  if (statement.isError) return <ErrorState headingLevel={3} onRetry={() => void statement.refetch()} />;

  const rows = newestFirst(statement.data ?? []);
  const oldest = rows[rows.length - 1];
  const hasOpening = rows.some((row) => row.kind === "opening");
  const mayHaveEarlier = !hasOpening && oldest !== undefined && monthOf(oldest.competence) === monthOf(range.from);

  return (
    <div className="flex flex-col gap-6">
      <StatementTable rows={rows} part="vacation" />
      <StatementTable rows={rows} part="thirteenth" />
      {mayHaveEarlier ? (
        <Button
          type="button"
          variant="outline"
          className="self-start max-md:h-11"
          disabled={statement.isFetching}
          onClick={() => setMonths((current) => current + PAGE_MONTHS)}
        >
          {STATEMENT_TEXTS.earlier}
        </Button>
      ) : null}
      <Collapsible>
        <CollapsibleTrigger asChild>
          <Button type="button" variant="ghost" className="group self-start px-0 max-md:h-11">
            {STATEMENT_TEXTS.howTitle}
            <ChevronDown aria-hidden="true" className="transition-transform group-data-[state=open]:rotate-180" />
          </Button>
        </CollapsibleTrigger>
        <CollapsibleContent>
          <p className="text-sm text-muted-foreground">{STATEMENT_TEXTS.how}</p>
        </CollapsibleContent>
      </Collapsible>
    </div>
  );
}

export function ProvisionStatementSheet({
  employeeId,
  name,
  competence,
  onClose,
  returnFocus,
}: {
  employeeId: string | null;
  name: string | null;
  competence: string;
  onClose: () => void;
  returnFocus: RefObject<HTMLElement | null>;
}) {
  const wide = useMediaQuery("(min-width: 1024px)", true);
  return (
    <Sheet
      open={employeeId !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <SheetContent
        side={wide ? "right" : "bottom"}
        className={wide ? "max-h-svh overflow-y-auto sm:max-w-2xl" : "h-svh max-h-svh overflow-y-auto"}
        onCloseAutoFocus={(event) => {
          if (returnFocus.current?.isConnected) {
            event.preventDefault();
            returnFocus.current.focus();
          }
        }}
      >
        {employeeId ? (
          <>
            <SheetHeader>
              <SheetTitle>{name ? STATEMENT_TEXTS.title(name) : STATEMENT_TEXTS.unnamed}</SheetTitle>
              <SheetDescription className="sr-only">{STATEMENT_TEXTS.description}</SheetDescription>
            </SheetHeader>
            <div className="px-4 pb-4">
              <Statement key={employeeId} employeeId={employeeId} competence={competence} />
            </div>
          </>
        ) : null}
      </SheetContent>
    </Sheet>
  );
}
