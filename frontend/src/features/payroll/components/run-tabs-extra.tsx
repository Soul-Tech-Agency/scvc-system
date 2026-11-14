"use client";

import { Fragment, useState } from "react";

import { DateTime, Money } from "@/components/shared/formatted-values";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { errorMessage } from "@/lib/api/api-error";

import type { Rubric } from "../api/rubrics";
import { useRunDiff } from "../api/runs";
import type { RubricNature, RunEmployeeData, VersionSummaryData } from "../api/types";
import { RUBRIC_NATURES } from "../lib/labels";

export const RUN_TABS_TEXTS = {
  rubricsCaption: "Rubricas da folha",
  groups: { earning: "Proventos", deduction: "Descontos", informative: "Informativas" } satisfies Record<RubricNature, string>,
  subtotal: (group: string) => `Subtotal de ${group.toLowerCase()}`,
  versionsCaption: "Versões da folha",
  current: "Atual",
  superseded: "Substituída",
  reversal: "Estorno",
  view: "Ver",
  compare: "Comparar com a atual",
  viewLabel: (number: number) => `Ver a versão ${number}`,
  compareLabel: (number: number) => `Comparar a versão ${number} com a atual`,
  diffTitle: (from: number, to: number) => `Mudanças da versão ${from} para a ${to}`,
  removed: "Funcionário removido",
  changes: { added: "Incluído", removed: "Retirado", changed: "Alterado", same: "Sem mudança" } as Record<string, string>,
  noChanges: "Nenhuma mudança entre as versões.",
};

type RubricRow = { rubric_id: string; employees: number; amount: number };

function rubricRows(employees: readonly RunEmployeeData[], nature: RubricNature): RubricRow[] {
  const rows = new Map<string, RubricRow>();
  for (const employee of employees) {
    const seen = new Set<string>();
    for (const line of employee.lines) {
      if (line.nature !== nature) continue;
      const row = rows.get(line.rubric_id) ?? { rubric_id: line.rubric_id, employees: 0, amount: 0 };
      row.amount += line.amount;
      if (!seen.has(line.rubric_id)) row.employees += 1;
      seen.add(line.rubric_id);
      rows.set(line.rubric_id, row);
    }
  }
  return [...rows.values()];
}

export function RunRubricsTab({
  employees,
  rubrics,
}: {
  employees: readonly RunEmployeeData[];
  rubrics: ReadonlyMap<string, Rubric>;
}) {
  return (
    <div className="overflow-x-auto">
      <Table>
        <TableCaption className="sr-only">{RUN_TABS_TEXTS.rubricsCaption}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead scope="col">Código</TableHead>
            <TableHead scope="col">Descrição</TableHead>
            <TableHead scope="col" className="text-right">Funcionários</TableHead>
            <TableHead scope="col" className="text-right">Valor total</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {RUBRIC_NATURES.map((nature) => {
            const rows = rubricRows(employees, nature).sort((a, b) =>
              (rubrics.get(a.rubric_id)?.code ?? "").localeCompare(rubrics.get(b.rubric_id)?.code ?? "", "pt-BR", { numeric: true }),
            );
            if (rows.length === 0) return null;
            const group = RUN_TABS_TEXTS.groups[nature];
            return (
              <Fragment key={nature}>
                <TableRow>
                  <TableHead scope="rowgroup" colSpan={4} className="bg-muted/50">
                    {group}
                  </TableHead>
                </TableRow>
                {rows.map((row) => (
                  <TableRow key={row.rubric_id}>
                    <TableCell className="font-mono tabular-nums">{rubrics.get(row.rubric_id)?.code ?? "—"}</TableCell>
                    <TableCell className="whitespace-normal">{rubrics.get(row.rubric_id)?.description ?? "—"}</TableCell>
                    <TableCell className="text-right tabular-nums">{row.employees}</TableCell>
                    <TableCell className="text-right">
                      <Money value={row.amount} />
                    </TableCell>
                  </TableRow>
                ))}
                <TableRow>
                  <TableHead scope="row" colSpan={3}>
                    {RUN_TABS_TEXTS.subtotal(group)}
                  </TableHead>
                  <TableCell className="text-right font-medium">
                    <Money value={rows.reduce((sum, row) => sum + row.amount, 0)} />
                  </TableCell>
                </TableRow>
              </Fragment>
            );
          })}
        </TableBody>
      </Table>
    </div>
  );
}

function DiffDialog({
  runId,
  current,
  against,
  onClose,
}: {
  runId: string;
  current: number;
  against: number | null;
  onClose: () => void;
}) {
  const diff = useRunDiff(runId, current, against);
  return (
    <Dialog
      open={against !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <DialogContent className="max-h-svh overflow-y-auto sm:max-w-2xl" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{RUN_TABS_TEXTS.diffTitle(against ?? 0, current)}</DialogTitle>
        </DialogHeader>
        {diff.isPending ? (
          <Skeleton className="h-24 w-full" />
        ) : diff.isError ? (
          <p role="alert" className="text-sm text-destructive">
            {errorMessage(diff.error)}
          </p>
        ) : (
          <ul className="flex flex-col gap-3" role="status">
            {diff.data.data.filter((change) => change.change !== "same").length === 0 ? (
              <li className="text-sm text-muted-foreground">{RUN_TABS_TEXTS.noChanges}</li>
            ) : null}
            {diff.data.data
              .filter((change) => change.change !== "same")
              .map((change) => (
                <li key={change.employee_id} className="flex flex-col gap-1 rounded-lg border p-3">
                  <span className="font-medium">
                    {change.employee_purged ? RUN_TABS_TEXTS.removed : change.employee_name} ·{" "}
                    {RUN_TABS_TEXTS.changes[change.change] ?? change.change}
                  </span>
                  <span className="text-sm tabular-nums">
                    Líquido{" "}
                    {change.before ? <Money value={change.before.net} /> : "—"} →{" "}
                    {change.after ? <Money value={change.after.net} /> : "—"}
                  </span>
                </li>
              ))}
          </ul>
        )}
      </DialogContent>
    </Dialog>
  );
}

export function RunVersionsTab({
  runId,
  versions,
  current,
  onView,
}: {
  runId: string;
  versions: readonly VersionSummaryData[];
  current: number;
  onView: (number: number) => void;
}) {
  const [comparing, setComparing] = useState<number | null>(null);
  const sorted = [...versions].sort((a, b) => b.number - a.number);
  return (
    <>
      <div className="overflow-x-auto">
        <Table>
          <TableCaption className="sr-only">{RUN_TABS_TEXTS.versionsCaption}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col">Versão</TableHead>
              <TableHead scope="col">Registrada em</TableHead>
              <TableHead scope="col">Situação</TableHead>
              <TableHead scope="col">
                <span className="sr-only">Ações</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {sorted.map((version) => (
              <TableRow key={version.number}>
                <TableCell className="tabular-nums">v{version.number}</TableCell>
                <TableCell>
                  <DateTime value={version.created_at} />
                </TableCell>
                <TableCell>
                  {version.void
                    ? RUN_TABS_TEXTS.reversal
                    : version.number === current
                      ? RUN_TABS_TEXTS.current
                      : RUN_TABS_TEXTS.superseded}
                </TableCell>
                <TableCell className="flex flex-wrap gap-2">
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    className="max-md:h-11"
                    aria-label={RUN_TABS_TEXTS.viewLabel(version.number)}
                    onClick={() => onView(version.number)}
                  >
                    {RUN_TABS_TEXTS.view}
                  </Button>
                  {version.number < current && !version.void ? (
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      className="max-md:h-11"
                      aria-label={RUN_TABS_TEXTS.compareLabel(version.number)}
                      onClick={() => setComparing(version.number)}
                    >
                      {RUN_TABS_TEXTS.compare}
                    </Button>
                  ) : null}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
      <DiffDialog runId={runId} current={current} against={comparing} onClose={() => setComparing(null)} />
    </>
  );
}
