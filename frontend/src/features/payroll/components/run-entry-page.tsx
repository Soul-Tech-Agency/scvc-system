"use client";

import { ListChecks, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryStates } from "nuqs";
import { useState } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { addMonths, currentMonthInBrasilia, isYearMonth } from "@/lib/month";

import { useRubrics } from "../api/rubrics";
import { useDraftDefaults, useRun } from "../api/runs";
import type { DraftEmployeeData, RunData } from "../api/types";
import { competenceDate, formatCompetence, monthOf } from "../lib/competence";
import { PAYROLL_NEW_RUN_PATH, PAYROLL_PATH, PAYROLL_RUBRICS_PATH, runPath } from "../lib/paths";
import { PAYROLL_CREATE, PAYROLL_READ } from "../lib/permissions";
import { blankEmployee, correctable, employeeFromDraft, employeeFromRun } from "../lib/run-form";
import type { RunFormInput } from "../schemas/run-schema";
import type { RubricOption } from "./run-employee-block";
import { RUN_FORM_TEXTS, RunForm } from "./run-form";

export const RUN_ENTRY_TEXTS = {
  back: "Folhas",
  noRubricsTitle: "Nenhuma rubrica cadastrada",
  noRubricsText: "Cadastre as rubricas do contador antes de registrar uma folha.",
  noRubricsLink: "Cadastrar rubricas",
  reversed: "Esta folha foi estornada e não pode ser corrigida. Para registrar a folha certa, crie uma nova folha.",
  backToRun: "Voltar para a folha",
  newRun: "Nova folha",
  reloaded: (number: number) => `Folha recarregada na versão ${number}.`,
};

function newDefaults(competence: string, draft: readonly DraftEmployeeData[]): RunFormInput {
  return {
    competence,
    run_type: "monthly",
    label: "",
    reported: { earnings: null, deductions: null, net: null },
    reason: "",
    employees: draft.length > 0 ? draft.map(employeeFromDraft) : [blankEmployee()],
  };
}

function correctionDefaults(run: RunData): RunFormInput {
  return {
    competence: monthOf(run.competence),
    run_type: run.run_type,
    label: run.label ?? "",
    reported: run.reported ?? { earnings: null, deductions: null, net: null },
    reason: "",
    employees: run.employees.map(employeeFromRun),
  };
}

function FormSkeleton() {
  return (
    <div className="flex flex-col gap-4" aria-busy="true">
      <Skeleton className="h-24 w-full" />
      <Skeleton className="h-64 w-full" />
      <Skeleton className="h-24 w-full" />
    </div>
  );
}

function RunEntry() {
  const [params] = useQueryStates({ corrigir: parseAsString, competencia: parseAsString });
  const correctingId = params.corrigir;
  const initialMonth = isYearMonth(params.competencia) ? params.competencia : addMonths(currentMonthInBrasilia(), -1);
  const rubrics = useRubrics();
  const run = useRun(correctingId);
  const draft = useDraftDefaults(correctingId ? null : competenceDate(initialMonth), "monthly");
  const [reloaded, setReloaded] = useState<number | null>(null);

  const failed = [rubrics, run, draft].find((query) => query.isLoadingError)?.error;
  const forbidden = [rubrics, run, draft].some(({ isLoadingError, error }) => isLoadingError && isApiError(error) && error.status === 403);
  if (forbidden) return <ForbiddenState />;
  if (correctingId && run.isLoadingError && isApiError(run.error) && run.error.status === 404) return <NotFoundState listName={RUN_ENTRY_TEXTS.back} listHref={PAYROLL_PATH} />;

  const detail = run.data?.data ?? null;
  const title = correctingId && detail ? RUN_FORM_TEXTS.correctTitle(formatCompetence(detail.competence)) : RUN_FORM_TEXTS.newTitle;
  const header = (
    <>
      <Link href={PAYROLL_PATH} className="mb-2 text-sm text-muted-foreground underline-offset-4 hover:underline">
        {RUN_ENTRY_TEXTS.back}
      </Link>
      <PageHeader
        title={title}
        description={correctingId && detail ? RUN_FORM_TEXTS.correcting(detail.current_number) : undefined}
      />
    </>
  );

  if (failed) {
    return (
      <div className="flex flex-col">
        {header}
        <ErrorAlert
          message={errorMessage(failed)}
          onRetry={() => {
            void rubrics.refetch();
            if (correctingId) void run.refetch();
            else void draft.refetch();
          }}
        />
      </div>
    );
  }

  if (rubrics.isPending || (correctingId ? run.isPending : draft.isPending)) {
    return (
      <div className="flex flex-col">
        {header}
        <FormSkeleton />
      </div>
    );
  }

  if (correctingId && detail && !correctable(detail)) {
    return (
      <div className="flex flex-col">
        {header}
        <Alert variant="warning">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{RUN_ENTRY_TEXTS.reversed}</p>
            <div className="flex flex-wrap gap-2">
              <Button asChild variant="outline" className="text-foreground">
                <Link href={runPath(detail.id)}>{RUN_ENTRY_TEXTS.backToRun}</Link>
              </Button>
              <Button asChild variant="outline" className="text-foreground">
                <Link href={PAYROLL_NEW_RUN_PATH}>{RUN_ENTRY_TEXTS.newRun}</Link>
              </Button>
            </div>
          </AlertDescription>
        </Alert>
      </div>
    );
  }

  const all = rubrics.data ?? [];
  const active: RubricOption[] = all
    .filter((rubric) => rubric.active)
    .map((rubric) => ({ id: rubric.id, code: rubric.code, description: rubric.description, nature: rubric.nature }));
  const natures = new Map(all.map((rubric) => [rubric.id, rubric.nature]));
  const used = new Set((detail?.employees ?? []).flatMap((employee) => employee.lines.map((line) => line.rubric_id)));
  const options = [
    ...active,
    ...all
      .filter((rubric) => !rubric.active && used.has(rubric.id))
      .map((rubric) => ({ id: rubric.id, code: rubric.code, description: rubric.description, nature: rubric.nature })),
  ];

  if (active.length === 0 && !correctingId) {
    return (
      <div className="flex flex-col">
        {header}
        <EmptyState
          icon={ListChecks}
          title={RUN_ENTRY_TEXTS.noRubricsTitle}
          description={RUN_ENTRY_TEXTS.noRubricsText}
          action={
            <Button asChild>
              <Link href={PAYROLL_RUBRICS_PATH}>{RUN_ENTRY_TEXTS.noRubricsLink}</Link>
            </Button>
          }
        />
      </div>
    );
  }

  const defaults = correctingId && detail ? correctionDefaults(detail) : newDefaults(initialMonth, draft.data ?? []);

  return (
    <div className="flex flex-col">
      {header}
      {reloaded !== null ? (
        <p role="status" className="mb-4 text-sm">
          {RUN_ENTRY_TEXTS.reloaded(reloaded)}
        </p>
      ) : null}
      <RunForm
        key={detail ? `${detail.id}-${detail.current_number}` : "new"}
        defaults={defaults}
        correction={correctingId && detail ? { runId: detail.id, baseNumber: detail.current_number } : null}
        rubrics={options}
        natureOf={(rubricId) => natures.get(rubricId) ?? null}
        onReload={async () => {
          const result = await run.refetch({ throwOnError: true });
          const number = result.data?.data.current_number;
          if (number !== undefined) setReloaded(number);
        }}
      />
    </div>
  );
}

export function RunEntryPage() {
  const canRead = useCan(PAYROLL_READ);
  const canCreate = useCan(PAYROLL_CREATE);
  return canRead && canCreate ? <RunEntry /> : <ForbiddenState />;
}
