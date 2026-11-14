"use client";

import { Info } from "lucide-react";

import { Money } from "@/components/shared/formatted-values";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { Table, TableBody, TableCaption, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useMediaQuery } from "@/lib/use-media-query";

import type { Rubric } from "../api/rubrics";
import type { RunEmployeeData } from "../api/types";
import { RUBRIC_NATURE_LABELS } from "../lib/labels";
import { hoursText, referenceText, sumTotals } from "../lib/run-form";

export const RUN_EMPLOYEES_TEXTS = {
  caption: (month: string) => `Funcionários da folha de ${month}`,
  removed: "Funcionário removido",
  removedHint: "Este funcionário foi removido do cadastro.",
  noJobTitle: "Cargo não disponível",
  removedAlert:
    "Este funcionário foi removido do cadastro. O nome e o cargo não estão mais disponíveis; os valores continuam na folha.",
  total: (count: number) => `Total (${count})`,
  open: (name: string) => `Abrir as rubricas de ${name}`,
  linesCaption: (name: string) => `Rubricas de ${name}`,
  noLines: "Nenhuma rubrica lançada para este funcionário.",
  sheetDescription: "Rubricas e bases do contador deste funcionário.",
};

function nameOf(employee: RunEmployeeData): string {
  return employee.employee_purged ? RUN_EMPLOYEES_TEXTS.removed : (employee.employee_name ?? RUN_EMPLOYEES_TEXTS.removed);
}

export function sortEmployees(employees: readonly RunEmployeeData[]): RunEmployeeData[] {
  const present = employees
    .filter((employee) => !employee.employee_purged)
    .sort((a, b) => (a.employee_name ?? "").localeCompare(b.employee_name ?? "", "pt-BR"));
  return [...present, ...employees.filter((employee) => employee.employee_purged)];
}

function Name({ employee }: { employee: RunEmployeeData }) {
  if (!employee.employee_purged) return <>{employee.employee_name}</>;
  return (
    <span className="text-muted-foreground" title={RUN_EMPLOYEES_TEXTS.removedHint}>
      {RUN_EMPLOYEES_TEXTS.removed}
      <span className="sr-only"> {RUN_EMPLOYEES_TEXTS.removedHint}</span>
    </span>
  );
}

function JobTitle({ value }: { value: string | null }) {
  if (value !== null) return <>{value}</>;
  return (
    <>
      <span aria-hidden="true">—</span>
      <span className="sr-only">{RUN_EMPLOYEES_TEXTS.noJobTitle}</span>
    </>
  );
}

function EmployeeSheet({
  employee,
  rubrics,
  onClose,
}: {
  employee: RunEmployeeData | null;
  rubrics: ReadonlyMap<string, Rubric>;
  onClose: () => void;
}) {
  const wide = useMediaQuery("(min-width: 1024px)", true);
  const name = employee ? nameOf(employee) : "";
  return (
    <Sheet
      open={employee !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <SheetContent side={wide ? "right" : "bottom"} className="max-h-svh overflow-y-auto sm:max-w-xl">
        {employee ? (
          <>
            <SheetHeader>
              <SheetTitle>{name}</SheetTitle>
              <SheetDescription className="sr-only">{RUN_EMPLOYEES_TEXTS.sheetDescription}</SheetDescription>
            </SheetHeader>
            <div className="flex flex-col gap-4 px-4 pb-4">
              <p className="text-sm text-muted-foreground">
                {[employee.job_title, `${hoursText(employee.monthly_hours)} h`].filter(Boolean).join(" · ")}
              </p>
              {employee.employee_purged ? (
                <Alert variant="info">
                  <Info aria-hidden="true" />
                  <AlertDescription>{RUN_EMPLOYEES_TEXTS.removedAlert}</AlertDescription>
                </Alert>
              ) : null}
              <p className="text-sm">
                Salário base <Money value={employee.base_salary} />
              </p>
              {employee.lines.length === 0 ? (
                <p className="text-sm text-muted-foreground">{RUN_EMPLOYEES_TEXTS.noLines}</p>
              ) : (
                <Table>
                  <TableCaption className="sr-only">{RUN_EMPLOYEES_TEXTS.linesCaption(name)}</TableCaption>
                  <TableHeader>
                    <TableRow>
                      <TableHead scope="col">Cód.</TableHead>
                      <TableHead scope="col">Descrição</TableHead>
                      <TableHead scope="col" className="text-right">Ref.</TableHead>
                      <TableHead scope="col">Natureza</TableHead>
                      <TableHead scope="col" className="text-right">Valor</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {[...employee.lines]
                      .sort((a, b) => a.position - b.position)
                      .map((line) => {
                        const rubric = rubrics.get(line.rubric_id);
                        return (
                          <TableRow key={`${line.rubric_id}-${line.position}`}>
                            <TableCell className="font-mono tabular-nums">{rubric?.code ?? "—"}</TableCell>
                            <TableCell className="whitespace-normal">{rubric?.description ?? "—"}</TableCell>
                            <TableCell className="text-right tabular-nums">{referenceText(line.reference) || "—"}</TableCell>
                            <TableCell>{RUBRIC_NATURE_LABELS[line.nature]}</TableCell>
                            <TableCell className="text-right">
                              <Money value={line.amount} />
                            </TableCell>
                          </TableRow>
                        );
                      })}
                  </TableBody>
                </Table>
              )}
              <p className="text-sm tabular-nums">
                Proventos <Money value={employee.totals.earnings} /> · Descontos <Money value={employee.totals.deductions} /> ·
                Líquido <Money value={employee.totals.net} />
              </p>
              <p className="text-sm text-muted-foreground tabular-nums">
                Base INSS <Money value={employee.inss_base} /> · Base FGTS <Money value={employee.fgts_base} /> · FGTS{" "}
                <Money value={employee.fgts_amount} /> · Base IRRF <Money value={employee.irrf_base} />
              </p>
            </div>
          </>
        ) : null}
      </SheetContent>
    </Sheet>
  );
}

export function RunEmployeesTab({
  month,
  employees,
  rubrics,
  openId,
  onOpen,
}: {
  month: string;
  employees: readonly RunEmployeeData[];
  rubrics: ReadonlyMap<string, Rubric>;
  openId: string | null;
  onOpen: (id: string | null) => void;
}) {
  const sorted = sortEmployees(employees);
  const total = sumTotals(employees.map((employee) => employee.totals));
  const fgts = employees.reduce((sum, employee) => sum + employee.fgts_amount, 0);
  const open = employees.find((employee) => employee.id === openId) ?? null;

  return (
    <>
      <div className="hidden overflow-x-auto md:block">
        <Table>
          <TableCaption className="sr-only">{RUN_EMPLOYEES_TEXTS.caption(month)}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col">Funcionário</TableHead>
              <TableHead scope="col">Cargo</TableHead>
              <TableHead scope="col" className="text-right">Salário base</TableHead>
              <TableHead scope="col" className="text-right">Horas/mês</TableHead>
              <TableHead scope="col" className="text-right">Proventos</TableHead>
              <TableHead scope="col" className="text-right">Descontos</TableHead>
              <TableHead scope="col" className="text-right">Líquido</TableHead>
              <TableHead scope="col" className="text-right">FGTS</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {sorted.map((employee) => (
              <TableRow key={employee.id}>
                <TableCell>
                  <Button
                    type="button"
                    variant="link"
                    className="h-auto p-0"
                    aria-label={RUN_EMPLOYEES_TEXTS.open(nameOf(employee))}
                    onClick={() => onOpen(employee.id)}
                  >
                    <Name employee={employee} />
                  </Button>
                </TableCell>
                <TableCell>
                  <JobTitle value={employee.job_title} />
                </TableCell>
                <TableCell className="text-right">
                  <Money value={employee.base_salary} />
                </TableCell>
                <TableCell className="text-right tabular-nums">{hoursText(employee.monthly_hours)} h</TableCell>
                <TableCell className="text-right">
                  <Money value={employee.totals.earnings} />
                </TableCell>
                <TableCell className="text-right">
                  <Money value={employee.totals.deductions} />
                </TableCell>
                <TableCell className="text-right">
                  <Money value={employee.totals.net} />
                </TableCell>
                <TableCell className="text-right">
                  <Money value={employee.fgts_amount} />
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
          <TableFooter>
            <TableRow>
              <TableHead scope="row" colSpan={4}>
                {RUN_EMPLOYEES_TEXTS.total(employees.length)}
              </TableHead>
              <TableCell className="text-right">
                <Money value={total.earnings} />
              </TableCell>
              <TableCell className="text-right">
                <Money value={total.deductions} />
              </TableCell>
              <TableCell className="text-right">
                <Money value={total.net} />
              </TableCell>
              <TableCell className="text-right">
                <Money value={fgts} />
              </TableCell>
            </TableRow>
          </TableFooter>
        </Table>
      </div>
      <ul aria-label={RUN_EMPLOYEES_TEXTS.caption(month)} className="flex flex-col gap-3 md:hidden">
        {sorted.map((employee) => (
          <li key={employee.id} className="flex flex-col gap-1 rounded-lg border p-3">
            <Button
              type="button"
              variant="link"
              className="h-auto justify-start p-0 text-left"
              aria-label={RUN_EMPLOYEES_TEXTS.open(nameOf(employee))}
              onClick={() => onOpen(employee.id)}
            >
              <Name employee={employee} />
            </Button>
            <span className="text-sm text-muted-foreground">
              <JobTitle value={employee.job_title} />
            </span>
            <span className="text-sm">
              Líquido <Money value={employee.totals.net} />
            </span>
            <span className="text-sm text-muted-foreground">
              FGTS <Money value={employee.fgts_amount} />
            </span>
          </li>
        ))}
      </ul>
      <EmployeeSheet employee={open} rubrics={rubrics} onClose={() => onOpen(null)} />
    </>
  );
}
