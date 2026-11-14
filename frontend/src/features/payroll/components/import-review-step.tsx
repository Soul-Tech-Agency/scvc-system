"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert, Info, TriangleAlert } from "lucide-react";
import { useForm, useWatch } from "react-hook-form";

import { useFileDownload } from "@/components/shared/download-button";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { MoneyInput } from "@/components/shared/money-input";
import { PendingButton } from "@/components/shared/pending-button";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Textarea } from "@/components/ui/textarea";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";

import type { ProblemData, TotalsData, ValidatedImportBody } from "../api/types";
import { problemsCsv } from "../lib/import-columns";
import {
  IMPORT_REASON_MAX,
  reportedTotalsSchema,
  type ReportedTotalsInput,
  type ReportedTotalsValues,
} from "../schemas/import-schema";
import { TotalsBadge } from "./payroll-badges";

export const IMPORT_REVIEW_TEXTS = {
  summary: (employees: number) =>
    employees === 1 ? "O arquivo tem 1 funcionário." : `O arquivo tem ${employees} funcionários.`,
  derivedTitle: "Calculado do arquivo",
  errorsTitle: (count: number) =>
    count === 1
      ? "1 problema no arquivo. Nada foi importado. Corrija o arquivo e escolha-o de novo."
      : `${count} problemas no arquivo. Nada foi importado. Corrija o arquivo e escolha-o de novo.`,
  warningsTitle: "Avisos do arquivo",
  problemsCaption: "Problemas do arquivo",
  more: (count: number) => `Mais ${count} problemas. Baixe a lista para ver todos.`,
  download: "Baixar lista de problemas (CSV)",
  reportedLegend: "Totais do contador",
  reportedHelp: "Os totais que estão no PDF do contador. A tela confere com o que veio do arquivo.",
  differs: "Os totais que você digitou não batem com os do arquivo. Você pode importar assim; a diferença fica marcada na folha.",
  blocked: (count: number) =>
    count === 1 ? "Corrija o problema do arquivo para importar." : `Corrija os ${count} problemas do arquivo para importar.`,
  importing: "Importando…",
  correcting: (type: string, month: string, current: number) =>
    `Já existe uma folha ${type} de ${month}. Esta importação será a versão ${current + 1}; a versão ${current} continua no histórico.`,
  reason: "Motivo da correção",
  reasonHelp: "O que mudou em relação à versão anterior. Aparece no histórico de versões.",
  submit: "Importar folha",
  back: "Voltar",
  replace: "Trocar o arquivo",
};

export const PROBLEMS_SHOWN = 50;
const PROBLEMS_FILE_NAME = "problemas-da-importacao.csv";

function ProblemsTable({ problems }: { problems: readonly ProblemData[] }) {
  const shown = problems.slice(0, PROBLEMS_SHOWN);
  return (
    <div className="flex flex-col gap-2">
      <div className="overflow-x-auto">
        <Table>
          <TableCaption className="sr-only">{IMPORT_REVIEW_TEXTS.problemsCaption}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col">Linha</TableHead>
              <TableHead scope="col">Campo</TableHead>
              <TableHead scope="col">Problema</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {shown.map((problem, index) => (
              <TableRow key={`${problem.row ?? "file"}-${problem.code}-${index}`}>
                <TableCell className="tabular-nums">{problem.row ?? "—"}</TableCell>
                <TableCell>{problem.column ?? "—"}</TableCell>
                <TableCell className="whitespace-normal">{problem.message}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
      {problems.length > PROBLEMS_SHOWN ? (
        <p className="text-sm text-muted-foreground">{IMPORT_REVIEW_TEXTS.more(problems.length - PROBLEMS_SHOWN)}</p>
      ) : null}
    </div>
  );
}

function DownloadProblems({ problems }: { problems: readonly ProblemData[] }) {
  const { download, pending, status } = useFileDownload(async () => ({
    blob: new Blob([`﻿${problemsCsv(problems)}`], { type: "text/csv;charset=utf-8" }),
    fileName: PROBLEMS_FILE_NAME,
  }));
  return (
    <span className="inline-flex">
      <PendingButton type="button" variant="outline" pending={pending} pendingLabel="Baixando…" onClick={() => void download()}>
        {IMPORT_REVIEW_TEXTS.download}
      </PendingButton>
      <span role="status" className="sr-only">
        {status}
      </span>
    </span>
  );
}

function Figures({ totals }: { totals: TotalsData }) {
  return (
    <dl className="grid grid-cols-1 gap-2 sm:grid-cols-3">
      <div className="flex flex-col">
        <dt className="text-sm text-muted-foreground">Proventos</dt>
        <dd className="font-medium tabular-nums">
          <Money value={totals.earnings} />
        </dd>
      </div>
      <div className="flex flex-col">
        <dt className="text-sm text-muted-foreground">Descontos</dt>
        <dd className="font-medium tabular-nums">
          <Money value={totals.deductions} />
        </dd>
      </div>
      <div className="flex flex-col">
        <dt className="text-sm text-muted-foreground">Líquido</dt>
        <dd className="font-medium tabular-nums">
          <Money value={totals.net} />
        </dd>
      </div>
    </dl>
  );
}

function sameTotals(typed: ReportedTotalsInput, derived: TotalsData): boolean | null {
  const values = [typed.earnings, typed.deductions, typed.net];
  if (values.some((value) => typeof value !== "number")) return null;
  return typed.earnings === derived.earnings && typed.deductions === derived.deductions && typed.net === derived.net;
}

export function ImportReviewStep({
  result,
  problems,
  commitAlert,
  existing,
  onRevalidate,
  onBack,
  onReplace,
  onCommit,
}: {
  result: ValidatedImportBody;
  problems: readonly ProblemData[];
  commitAlert: { message: string; actionLabel: string } | null;
  existing: { currentNumber: number; description: { type: string; month: string } } | null;
  onRevalidate: () => void;
  onBack: () => void;
  onReplace: () => void;
  onCommit: (reported: TotalsData, reason: string) => Promise<void>;
}) {
  const form = useForm<ReportedTotalsInput, unknown, ReportedTotalsValues>({
    resolver: zodResolver(reportedTotalsSchema({ correcting: existing !== null })),
    mode: "onTouched",
    defaultValues: { earnings: null, deductions: null, net: null, reason: "" },
  });
  const typed = useWatch({ control: form.control });
  const errors = problems.filter((problem) => problem.severity === "error");
  const warnings = problems.filter((problem) => problem.severity === "warning");
  const blocked = errors.length > 0;
  const matches = sameTotals(typed as ReportedTotalsInput, result.totals);

  return (
    <div className="flex flex-col gap-6">
      {blocked ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertTitle>{IMPORT_REVIEW_TEXTS.errorsTitle(errors.length)}</AlertTitle>
        </Alert>
      ) : null}
      {commitAlert ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{commitAlert.message}</p>
            <Button type="button" variant="outline" className="text-foreground" onClick={onRevalidate}>
              {commitAlert.actionLabel}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      {blocked ? (
        <section aria-label={IMPORT_REVIEW_TEXTS.problemsCaption} className="flex flex-col gap-3">
          <div>
            <DownloadProblems problems={problems} />
          </div>
          <ProblemsTable problems={errors} />
        </section>
      ) : (
        <section aria-labelledby="import-derived" className="flex flex-col gap-3">
          <p>{IMPORT_REVIEW_TEXTS.summary(result.employees)}</p>
          <h3 id="import-derived" className="font-semibold">
            {IMPORT_REVIEW_TEXTS.derivedTitle}
          </h3>
          <Figures totals={result.totals} />
        </section>
      )}
      {warnings.length > 0 ? (
        <Alert variant="warning">
          <TriangleAlert aria-hidden="true" />
          <AlertTitle>{IMPORT_REVIEW_TEXTS.warningsTitle}</AlertTitle>
          <AlertDescription>
            <ul className="flex flex-col gap-1">
              {warnings.slice(0, PROBLEMS_SHOWN).map((warning, index) => (
                <li key={`${warning.row ?? "file"}-${warning.code}-${index}`}>
                  {warning.row === null ? warning.message : `Linha ${warning.row}: ${warning.message}`}
                </li>
              ))}
            </ul>
          </AlertDescription>
        </Alert>
      ) : null}
      <Form
        form={form}
        onSubmit={(values) =>
          onCommit({ earnings: values.earnings, deductions: values.deductions, net: values.net }, values.reason)
        }
        warnOnLeave={false}
        className="gap-4"
      >
        {existing && !blocked ? (
          <>
            <Alert variant="info">
              <Info aria-hidden="true" />
              <AlertDescription>
                {IMPORT_REVIEW_TEXTS.correcting(existing.description.type, existing.description.month, existing.currentNumber)}
              </AlertDescription>
            </Alert>
            <FormField
              control={form.control}
              name="reason"
              label={IMPORT_REVIEW_TEXTS.reason}
              description={IMPORT_REVIEW_TEXTS.reasonHelp}
              render={({ field, controlProps }) => <Textarea {...controlProps} {...field} rows={2} maxLength={IMPORT_REASON_MAX} />}
            />
          </>
        ) : null}
        {blocked ? null : (
          <FieldSet className="gap-3">
            <FieldLegend>{IMPORT_REVIEW_TEXTS.reportedLegend}</FieldLegend>
            <FieldDescription>{IMPORT_REVIEW_TEXTS.reportedHelp}</FieldDescription>
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
              {(["earnings", "deductions", "net"] as const).map((name) => (
                <FormField
                  key={name}
                  control={form.control}
                  name={name}
                  label={name === "earnings" ? "Proventos" : name === "deductions" ? "Descontos" : "Líquido"}
                  render={({ field, controlProps }) => (
                    <MoneyInput {...controlProps} ref={field.ref} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
                  )}
                />
              ))}
            </div>
            {matches === null ? null : (
              <div className="flex flex-col items-start gap-2">
                <TotalsBadge status={matches ? "matches" : "differs"} />
                {matches ? null : (
                  <Alert variant="warning">
                    <TriangleAlert aria-hidden="true" />
                    <AlertDescription>{IMPORT_REVIEW_TEXTS.differs}</AlertDescription>
                  </Alert>
                )}
              </div>
            )}
          </FieldSet>
        )}
        <div className="flex flex-col gap-2">
          <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <Button type="button" variant="outline" className="max-sm:h-11" onClick={onBack}>
              {IMPORT_REVIEW_TEXTS.back}
            </Button>
            <Button type="button" variant="outline" className="max-sm:h-11" onClick={onReplace}>
              {IMPORT_REVIEW_TEXTS.replace}
            </Button>
            <SubmitButton
              pendingLabel={IMPORT_REVIEW_TEXTS.importing}
              className="max-sm:h-11"
              disabled={blocked}
              aria-describedby={blocked ? "import-blocked" : undefined}
            >
              {IMPORT_REVIEW_TEXTS.submit}
            </SubmitButton>
          </div>
          {blocked ? (
            <p id="import-blocked" className="text-sm text-muted-foreground sm:text-right">
              {IMPORT_REVIEW_TEXTS.blocked(errors.length)}
            </p>
          ) : null}
        </div>
      </Form>
    </div>
  );
}
