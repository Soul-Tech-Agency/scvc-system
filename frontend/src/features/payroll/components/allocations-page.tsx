"use client";

import { Info, Split } from "lucide-react";
import { parseAsBoolean, parseAsString, useQueryStates } from "nuqs";
import { useState } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { currentMonthInBrasilia, isYearMonth } from "@/lib/month";
import { formatPercent, rateFromHundredths } from "@/lib/percent";
import { cn } from "@/lib/utils";

import { useAllocations, type AllocationRow } from "../api/allocations";
import { useCostCenters, type CostCenter } from "../api/cost-centers";
import { competenceDate, formatCompetence } from "../lib/competence";
import { PAYROLL_CREATE, PAYROLL_READ } from "../lib/permissions";
import { AllocationDialog } from "./allocation-dialog";
import { CompetenceSelect } from "./competence-select";
import { ScrollTable } from "./scroll-table";

export const ALLOCATIONS_TEXTS = {
  title: "Rateio",
  intro: "Para quem trabalha em mais de um setor, diga quanto do custo vai para cada um. A soma é sempre 100%.",
  caption: (month: string) => `Rateio dos funcionários em ${month}`,
  removedPerson: "Funcionário removido",
  removedSector: "Setor removido",
  pending: "Para revisar",
  pendingCount: (count: number) =>
    count === 1
      ? "1 funcionário está sem setor ou com rateio em setor removido. Confira para onde vai o custo dele."
      : `${count} funcionários estão sem setor ou com rateio em setor removido. Confira para onde vai o custo deles.`,
  onlyPending: "Ver só estes",
  showAll: "Ver todos",
  change: "Mudar",
  changeOf: (name: string) => `Mudar o rateio de ${name}`,
  emptyTitle: (month: string) => `Nenhum funcionário em ${month}`,
  emptyDescription: "Aparecem aqui os funcionários que trabalhavam na companhia no mês.",
};

const SOURCE_LABELS: Record<string, string> = {
  month: "Definido no mês",
  default: "Rateio padrão",
  employee_field: "Setor do cadastro",
  fallback: "Sem setor",
};

function nameOf(row: AllocationRow): string {
  return row.employee_purged || row.employee_name === null ? ALLOCATIONS_TEXTS.removedPerson : row.employee_name;
}

function linesText(row: AllocationRow, sectors: readonly CostCenter[]): string {
  return row.lines
    .map((line) => {
      const sector = sectors.find((each) => each.id === line.cost_center_id)?.name ?? ALLOCATIONS_TEXTS.removedSector;
      return `${sector} ${formatPercent(rateFromHundredths(line.share))}`;
    })
    .join(" · ");
}

function AllocationsView() {
  const canChange = useCan(PAYROLL_CREATE);
  const [params, setParams] = useQueryStates({
    competencia: parseAsString,
    revisar: parseAsBoolean.withDefault(false),
  });
  const competence = isYearMonth(params.competencia) ? params.competencia : currentMonthInBrasilia();
  const allocations = useAllocations(competenceDate(competence));
  const sectors = useCostCenters();
  const [editing, setEditing] = useState<AllocationRow | null>(null);
  const month = formatCompetence(competenceDate(competence));
  const all = [...(allocations.data ?? [])].sort((a, b) => nameOf(a).localeCompare(nameOf(b), "pt-BR"));
  const pending = all.filter((row) => row.pending).length;
  const rows = params.revisar && pending > 0 ? all.filter((row) => row.pending) : all;

  return (
    <div className="flex flex-col">
      <PageHeader
        title={ALLOCATIONS_TEXTS.title}
        actions={<CompetenceSelect value={competence} onChange={(next) => void setParams({ competencia: next })} />}
      />
      <p className="mb-4 text-sm text-muted-foreground">{ALLOCATIONS_TEXTS.intro}</p>
      {allocations.isError || sectors.isError ? (
        <ErrorState
          onRetry={() => {
            void allocations.refetch();
            void sectors.refetch();
          }}
        />
      ) : allocations.isPending || sectors.isPending ? (
        <LoadingState rows={6} mobileRows={5} />
      ) : all.length === 0 ? (
        <EmptyState icon={Split} title={ALLOCATIONS_TEXTS.emptyTitle(month)} description={ALLOCATIONS_TEXTS.emptyDescription} />
      ) : (
        <div
          className={cn("flex flex-col gap-4", allocations.isPlaceholderData && "opacity-60")}
          aria-busy={allocations.isPlaceholderData || undefined}
        >
          {pending > 0 ? (
            <Alert variant="info" role="status">
              <Info aria-hidden="true" />
              <AlertDescription className="flex flex-col items-start gap-2">
                <p>{ALLOCATIONS_TEXTS.pendingCount(pending)}</p>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  className="text-foreground"
                  onClick={() => void setParams({ revisar: params.revisar ? null : true })}
                >
                  {params.revisar ? ALLOCATIONS_TEXTS.showAll : ALLOCATIONS_TEXTS.onlyPending}
                </Button>
              </AlertDescription>
            </Alert>
          ) : null}
          <ScrollTable label={ALLOCATIONS_TEXTS.caption(month)}>
            <TableCaption className="sr-only">{ALLOCATIONS_TEXTS.caption(month)}</TableCaption>
            <TableHeader>
              <TableRow>
                <TableHead scope="col">Funcionário</TableHead>
                <TableHead scope="col">Vai para</TableHead>
                <TableHead scope="col">Origem</TableHead>
                {canChange ? (
                  <TableHead scope="col">
                    <span className="sr-only">Ações</span>
                  </TableHead>
                ) : null}
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map((row) => (
                <TableRow key={row.employee_id}>
                  <TableCell className="whitespace-normal font-medium wrap-anywhere">{nameOf(row)}</TableCell>
                  <TableCell className="whitespace-normal">
                    <span className="flex flex-wrap items-center gap-2">
                      {linesText(row, sectors.data)}
                      {row.pending ? <Badge variant="outline">{ALLOCATIONS_TEXTS.pending}</Badge> : null}
                    </span>
                  </TableCell>
                  <TableCell>{SOURCE_LABELS[row.source]}</TableCell>
                  {canChange ? (
                    <TableCell className="text-right">
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="max-md:h-11"
                        aria-label={ALLOCATIONS_TEXTS.changeOf(nameOf(row))}
                        disabled={allocations.isPlaceholderData}
                        onClick={() => setEditing(row)}
                      >
                        {ALLOCATIONS_TEXTS.change}
                      </Button>
                    </TableCell>
                  ) : null}
                </TableRow>
              ))}
            </TableBody>
          </ScrollTable>
        </div>
      )}
      <AllocationDialog
        row={editing}
        name={editing ? nameOf(editing) : ""}
        competence={competence}
        sectors={sectors.data ?? []}
        onClose={() => setEditing(null)}
      />
    </div>
  );
}

export function AllocationsPage() {
  return useCan(PAYROLL_READ) ? <AllocationsView /> : <ForbiddenState />;
}
