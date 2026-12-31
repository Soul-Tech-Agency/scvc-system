"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { parseAsString, useQueryState } from "nuqs";
import { useState } from "react";

import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { addMonths, currentMonthInBrasilia, isYearMonth } from "@/lib/month";
import { notify } from "@/lib/notify";

import { useCommitImport, useValidateImport } from "../api/imports";
import { fetchRuns, type RunSummary } from "../api/runs";
import type { ProblemData, TotalsData, ValidatedImportBody } from "../api/types";
import { competenceDate, formatCompetence } from "../lib/competence";
import { columnsOf, readFileHead, suggestMapping, type FileHead } from "../lib/import-columns";
import { RUN_TYPE_LABELS } from "../lib/labels";
import { PAYROLL_PATH, runPath } from "../lib/paths";
import { PAYROLL_CREATE, PAYROLL_READ } from "../lib/permissions";
import { IMPORT_MESSAGES, LABELLED_RUN_TYPES, type ImportFileInput, type ImportFileValues } from "../schemas/import-schema";
import { ImportColumnsStep } from "./import-columns-step";
import { ImportFileStep } from "./import-file-step";
import { ImportReviewStep } from "./import-review-step";

export const RUN_IMPORT_TEXTS = {
  title: "Importar folha",
  back: "Folhas",
  progress: (step: number) => `Etapa ${step} de 3`,
  steps: ["O arquivo", "As colunas", "Conferir"] as const,
  xlsxNote: "No Excel, só a primeira aba visível é lida, com as linhas escondidas. As colunas precisam ter os nomes do modelo, e as horas vão como número (220,00), não como hora (220:00).",
  validating: "Conferindo o arquivo…",
  revalidateFile: "Validar o arquivo de novo",
  revalidate: "Validar de novo",
  imported: (month: string) => `Folha de ${month} importada.`,
};

type Step = 1 | 2 | 3;

function isProblem(value: unknown): value is ProblemData {
  return typeof value === "object" && value !== null && "message" in value && "severity" in value;
}

function problemsOf(error: unknown): ProblemData[] | null {
  if (!isApiError(error)) return null;
  const problems = error.details.problems;
  return Array.isArray(problems) ? problems.filter(isProblem) : null;
}

async function findExistingRun(values: ImportFileValues): Promise<RunSummary | null> {
  const competence = competenceDate(values.competence);
  const label = LABELLED_RUN_TYPES.includes(values.run_type) ? values.label.trim() : null;
  const runs = await fetchRuns({ from: competence, to: competence, run_type: values.run_type, per_page: 100 });
  return runs.data.find((run) => run.competence === competence && (run.label ?? null) === label) ?? null;
}

function isCsv(file: File): boolean {
  return file.name.toLowerCase().endsWith(".csv");
}

function RunImport() {
  const router = useRouter();
  const [presetMonth] = useQueryState("competencia", parseAsString);
  const [step, setStep] = useState<Step>(1);
  const [choices, setChoices] = useState<ImportFileValues | null>(null);
  const [head, setHead] = useState<FileHead | null>(null);
  const [mapping, setMapping] = useState<Record<string, string | null>>({});
  const [result, setResult] = useState<ValidatedImportBody | null>(null);
  const [problems, setProblems] = useState<ProblemData[]>([]);
  const [existing, setExisting] = useState<{ currentNumber: number } | null>(null);
  const [commitAlert, setCommitAlert] = useState<{ message: string; actionLabel: string } | null>(null);
  const validate = useValidateImport();
  const commit = useCommitImport();

  const defaults: ImportFileInput = choices
    ? { competence: choices.competence, run_type: choices.run_type, label: choices.label, file: null }
    : {
        competence: isYearMonth(presetMonth) ? presetMonth : addMonths(currentMonthInBrasilia(), -1),
        run_type: "monthly",
        label: "",
        file: null,
      };

  const runValidation = async (values: ImportFileValues, columns: Record<string, string> | null): Promise<string | null> => {
    setCommitAlert(null);
    try {
      const body = await validate.mutateAsync({
        file: values.file,
        competence: competenceDate(values.competence),
        runType: values.run_type,
        columns,
      });
      const found = await findExistingRun(values);
      setExisting(found ? { currentNumber: found.current_number } : null);
      setResult(body);
      setProblems(body.data.problems);
      setStep(3);
      return null;
    } catch (error) {
      if (isApiError(error) && error.status === 422 && error.field === "file") {
        setStep(1);
        return error.message;
      }
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
      return null;
    }
  };

  const chooseFile = async (values: ImportFileValues): Promise<string | null> => {
    setChoices(values);
    if (!isCsv(values.file)) {
      setHead(null);
      return runValidation(values, null);
    }
    let read: FileHead;
    try {
      read = await readFileHead(values.file);
    } catch {
      return IMPORT_MESSAGES.unreadable;
    }
    if (read.header.length === 0 || read.rows.length === 0) return IMPORT_MESSAGES.noRows;
    setHead(read);
    setMapping(suggestMapping(read.header));
    setStep(2);
    return null;
  };

  const commitRun = async (reported: TotalsData, reason: string) => {
    if (!result || !choices) return;
    setCommitAlert(null);
    try {
      const run = await commit.mutateAsync({
        id: result.data.id,
        body: {
          reported,
          ...(LABELLED_RUN_TYPES.includes(choices.run_type) ? { label: choices.label } : {}),
          ...(existing ? { base_number: existing.currentNumber, reason } : {}),
        },
      });
      notify.success(RUN_IMPORT_TEXTS.imported(formatCompetence(run.competence)));
      router.push(runPath(run.id));
    } catch (error) {
      const found = problemsOf(error);
      if (found) {
        setProblems(found);
        return;
      }
      if (isApiError(error) && ["import_expired", "import_file_changed"].includes(error.code)) {
        setCommitAlert({ message: error.message, actionLabel: RUN_IMPORT_TEXTS.revalidateFile });
        return;
      }
      if (isApiError(error) && error.code === "run_changed") {
        setCommitAlert({ message: error.message, actionLabel: RUN_IMPORT_TEXTS.revalidate });
        return;
      }
      throw error;
    }
  };

  return (
    <div className="flex flex-col">
      <Link href={PAYROLL_PATH} className="mb-2 text-sm text-muted-foreground underline-offset-4 hover:underline">
        {RUN_IMPORT_TEXTS.back}
      </Link>
      <PageHeader title={RUN_IMPORT_TEXTS.title} />
      <div className="mb-6 flex flex-col gap-1">
        <p className="text-sm text-muted-foreground">{RUN_IMPORT_TEXTS.progress(step)}</p>
        <h2 className="text-lg font-semibold">{RUN_IMPORT_TEXTS.steps[step - 1]}</h2>
      </div>
      {step === 1 ? (
        <>
          <ImportFileStep defaults={defaults} onCancel={() => router.push(PAYROLL_PATH)} onSubmit={chooseFile} />
          {validate.isPending ? (
            <p role="status" className="mt-4 text-sm">
              {RUN_IMPORT_TEXTS.validating}
            </p>
          ) : null}
          <p className="mt-4 text-sm text-muted-foreground">{RUN_IMPORT_TEXTS.xlsxNote}</p>
        </>
      ) : null}
      {step === 2 && head && choices ? (
        <ImportColumnsStep
          head={head}
          mapping={mapping}
          onChange={setMapping}
          onBack={() => setStep(1)}
          pending={validate.isPending}
          onContinue={() => void runValidation(choices, columnsOf(mapping))}
        />
      ) : null}
      {step === 3 && result ? (
        <ImportReviewStep
          result={result}
          problems={problems}
          commitAlert={commitAlert}
          existing={
            existing && choices
              ? {
                  currentNumber: existing.currentNumber,
                  description: { type: RUN_TYPE_LABELS[choices.run_type], month: formatCompetence(competenceDate(choices.competence)) },
                }
              : null
          }
          onRevalidate={() => {
            setCommitAlert(null);
            setStep(1);
          }}
          onBack={() => setStep(head ? 2 : 1)}
          onReplace={() => setStep(1)}
          onCommit={commitRun}
        />
      ) : null}
      {step === 3 && !result ? <Skeleton className="h-40 w-full" /> : null}
    </div>
  );
}

export function RunImportPage() {
  const canRead = useCan(PAYROLL_READ);
  const canCreate = useCan(PAYROLL_CREATE);
  return canRead && canCreate ? <RunImport /> : <ForbiddenState />;
}
