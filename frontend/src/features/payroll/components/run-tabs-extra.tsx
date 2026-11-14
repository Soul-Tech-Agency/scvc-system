"use client";

import { Fragment, useState } from "react";

import { DateTime, Money } from "@/components/shared/formatted-values";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";

import type { Rubric } from "../api/rubrics";
import { useRunDiff } from "../api/runs";
import type { EmployeeDiffData, RubricNature, RunEmployeeData, VersionSummaryData } from "../api/types";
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
  changes: { added: "Entrou na folha", removed: "Saiu da folha", changed: "Alterado" } as Record<string, string>,
  fields: {
    job_title: "Cargo",
    base_salary: "Salário base",
    monthly_hours: "Horas/mês",
    bases: "Bases",
    lines: "Rubricas",
  } as Record<string, string>,
  changed: (fields: string) => `Mudou: ${fields}`,
  summary: (counts: { changed: number; added: number; removed: number; same: number }) =>
    [
      counts.changed ? `${counts.changed} ${counts.changed === 1 ? "alterado" : "alterados"}` : null,
      counts.added ? `${counts.added} ${counts.added === 1 ? "entrou" : "entraram"}` : null,
      counts.removed ? `${counts.removed} ${counts.removed === 1 ? "saiu" : "saíram"}` : null,
      counts.same ? `${counts.same} sem mudança` : null,
    ]
      .filter(Boolean)
      .join(" · "),
  closing: "Para conferir as rubricas, abra o funcionário em cada versão.",
  noChanges: (from: number, to: number) =>
    `Nenhuma mudança nos funcionários entre a versão ${from} e a ${to}. Os totais do contador de cada versão estão na lista de versões.`,
  diffError: "Não foi possível comparar as versões.",
  retry: "Tentar de novo",
  becomes: "passou para",
  openVersion: "Para ver os totais calculados de uma versão, abra a versão.",
  unknownMember: "membro não identificado",
  reason: (text: string) => `Motivo: ${text}`,
  sources: { manual: "Manual", file_import: "Importada" } as Record<string, string>,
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

const TOTAL_LABELS = [
  ["earnings", "Proventos"],
  ["deductions", "Descontos"],
  ["net", "Líquido"],
] as const;

function DiffTotals({ entry }: { entry: EmployeeDiffData }) {
  const single = entry.change === "added" ? entry.after : entry.change === "removed" ? entry.before : null;
  if (single) {
    return (
      <span className="text-sm tabular-nums">
        {TOTAL_LABELS.map(([key, label], index) => (
          <Fragment key={key}>
            {index > 0 ? " · " : null}
            {label} <Money value={single[key]} />
          </Fragment>
        ))}
      </span>
    );
  }
  return (
    <>
      {TOTAL_LABELS.map(([key, label]) => {
        const before = entry.before?.[key] ?? null;
        const after = entry.after?.[key] ?? null;
        return (
          <span key={key} className="text-sm tabular-nums">
            {label}{" "}
            {before !== null && after !== null && before === after ? (
              <Money value={after} />
            ) : (
              <>
                {before === null ? "—" : <Money value={before} />} <span aria-hidden="true">→</span>{" "}
                <span className="sr-only">{RUN_TABS_TEXTS.becomes}</span> {after === null ? "—" : <Money value={after} />}
              </>
            )}
          </span>
        );
      })}
    </>
  );
}

function DiffList({ entries, from, to }: { entries: readonly EmployeeDiffData[]; from: number; to: number }) {
  const counts = { changed: 0, added: 0, removed: 0, same: 0 };
  for (const entry of entries) {
    if (entry.change in counts) counts[entry.change as keyof typeof counts] += 1;
  }
  const shown = entries.filter((entry) => entry.change !== "same");
  if (shown.length === 0) {
    return (
      <p role="status" className="text-sm text-muted-foreground">
        {RUN_TABS_TEXTS.noChanges(from, to)}
      </p>
    );
  }
  return (
    <div role="status" className="flex flex-col gap-3">
      <p className="text-sm">{RUN_TABS_TEXTS.summary(counts)}</p>
      <ul className="flex flex-col gap-3">
        {shown.map((entry) => (
          <li key={entry.employee_id} className="flex flex-col gap-1 rounded-lg border p-3">
            <h3 className="flex flex-wrap items-center gap-2 font-medium">
              {entry.employee_purged ? RUN_TABS_TEXTS.removed : (entry.employee_name ?? RUN_TABS_TEXTS.removed)}
              <Badge variant="outline">{RUN_TABS_TEXTS.changes[entry.change] ?? entry.change}</Badge>
            </h3>
            {entry.fields.length > 0 ? (
              <span className="text-sm text-muted-foreground">
                {RUN_TABS_TEXTS.changed(entry.fields.map((field) => RUN_TABS_TEXTS.fields[field] ?? field).join(", "))}
              </span>
            ) : null}
            <DiffTotals entry={entry} />
          </li>
        ))}
      </ul>
      <p className="text-sm text-muted-foreground">{RUN_TABS_TEXTS.closing}</p>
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
          <div className="flex flex-col gap-3" aria-busy="true">
            {Array.from({ length: 3 }, (_, index) => (
              <Skeleton key={index} className="h-16 w-full" />
            ))}
          </div>
        ) : diff.isError ? (
          <div role="alert" className="flex flex-col items-start gap-2">
            <p className="text-sm text-destructive">{RUN_TABS_TEXTS.diffError}</p>
            <Button type="button" variant="outline" onClick={() => void diff.refetch()}>
              {RUN_TABS_TEXTS.retry}
            </Button>
          </div>
        ) : (
          <DiffList entries={diff.data.data} from={against ?? 0} to={current} />
        )}
      </DialogContent>
    </Dialog>
  );
}

export function MemberName({ name }: { name: string | null | undefined }) {
  if (name === undefined) return null;
  if (name) return <>{name}</>;
  return (
    <>
      <span aria-hidden="true">—</span>
      <span className="sr-only">{RUN_TABS_TEXTS.unknownMember}</span>
    </>
  );
}

export function RunVersionsTab({
  runId,
  versions,
  current,
  memberName,
  onView,
}: {
  runId: string;
  versions: readonly VersionSummaryData[];
  current: number;
  memberName: (userId: string) => string | null | undefined;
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
              <TableHead scope="col">Por</TableHead>
              <TableHead scope="col">Origem</TableHead>
              <TableHead scope="col">Totais do contador</TableHead>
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
                <TableCell className="whitespace-normal">
                  <DateTime value={version.created_at} />
                  {version.reason ? (
                    <span className="block text-sm text-muted-foreground">{RUN_TABS_TEXTS.reason(version.reason)}</span>
                  ) : null}
                </TableCell>
                <TableCell>
                  <MemberName name={memberName(version.created_by)} />
                </TableCell>
                <TableCell>{RUN_TABS_TEXTS.sources[version.source] ?? "—"}</TableCell>
                <TableCell className="whitespace-normal tabular-nums">
                  {version.reported ? (
                    <>
                      Proventos <Money value={version.reported.earnings} /> · Descontos <Money value={version.reported.deductions} /> ·
                      Líquido <Money value={version.reported.net} />
                    </>
                  ) : (
                    "—"
                  )}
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
      <p className="mt-2 text-sm text-muted-foreground">{RUN_TABS_TEXTS.openVersion}</p>
      <DiffDialog runId={runId} current={current} against={comparing} onClose={() => setComparing(null)} />
    </>
  );
}
