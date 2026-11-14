"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info, Plus, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { useFieldArray, useForm, useWatch } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MoneyInput } from "@/components/shared/money-input";
import { MonthInput } from "@/components/shared/month-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { isApiError } from "@/lib/api/api-error";
import { FORM_ALERT_ERROR, type ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";

import { useCorrectRun, useDraftDefaults, useRecordRun } from "../api/runs";
import type { RubricNature, RunType, TotalsData } from "../api/types";
import { competenceDate, formatCompetence } from "../lib/competence";
import { RELOAD_RUN_LABEL, isConflict } from "../lib/conflict";
import { RUN_TYPES, RUN_TYPE_LABELS } from "../lib/labels";
import { PAYROLL_PATH, runPath } from "../lib/paths";
import { blankEmployee, employeeBody, sumTotals, totalsOf } from "../lib/run-form";
import {
  LABELLED_TYPES,
  REASON_MAX,
  RUN_MESSAGES,
  runSchema,
  type RunFormInput,
  type RunFormValues,
} from "../schemas/run-schema";
import { ConflictAlert } from "./conflict-alert";
import { TotalsBadge } from "./payroll-badges";
import { RunEmployeeBlock, type RubricOption } from "./run-employee-block";

export const RUN_FORM_TEXTS = {
  newTitle: "Registrar folha",
  correctTitle: (month: string) => `Corrigir folha de ${month}`,
  correcting: (number: number) => `Você está corrigindo a versão ${number}. Salvar cria a versão ${number + 1}.`,
  sectionRun: "A folha",
  sectionEmployees: "Funcionários",
  sectionReview: "Conferir",
  competenceHelp: "O mês trabalhado.",
  runTypeHelp: "A mensal é a folha do mês. As outras são as que o contador calcula à parte.",
  provisionsHelp: "Os valores desta folha consomem as provisões de férias e de 13º dos funcionários.",
  labelHelp: "Para diferenciar duas folhas do mesmo tipo no mês, por exemplo o nome do funcionário.",
  source: "Manual",
  reportedLegend: "Totais do contador",
  reportedHelp: "Os totais que estão no PDF do contador. A tela confere com o que você digitar abaixo.",
  reasonHelp: "O que mudou em relação à versão anterior. Aparece no histórico de versões.",
  addEmployee: "Adicionar funcionário",
  derived: "Calculado pelo que você digitou",
  accountant: "Totais do contador",
  differs: "Os totais que você digitou não batem com os do contador. Você pode registrar assim; a diferença fica marcada na folha.",
  nextVersion: (next: number, month: string, current: number) =>
    `Esta será a versão ${next} da folha de ${month}. A versão ${current} continua no histórico.`,
  employeesCount: (count: number) => (count === 1 ? "1 funcionário" : `${count} funcionários`),
  submitNew: "Registrar folha",
  submitCorrection: "Registrar correção",
  pending: "Registrando…",
  cancel: "Cancelar",
  recorded: (month: string) => `Folha de ${month} registrada.`,
  corrected: (month: string, number: number) => `Correção da folha de ${month} registrada. Agora ela está na versão ${number}.`,
  runExists: (type: string, month: string) => `Já existe uma folha ${type} de ${month}. Para mudar, corrija a que existe.`,
  openRun: "Abrir a folha",
  changedTitle: "A folha mudou enquanto você corrigia",
  changedNote: "O que você digitou continua nesta tela até você recarregar.",
  seeCurrent: "Ver a versão atual",
  reloadTitle: "Recarregar e perder o que você digitou?",
  reloadBody: "A tela carrega a versão mais recente da folha. Os valores digitados aqui serão perdidos.",
  reload: "Recarregar",
  back: "Voltar",
  discardTitle: (correcting: boolean) => (correcting ? "Descartar a correção?" : "Descartar a folha?"),
  discardBody: "Os valores digitados serão perdidos. Eles não ficam guardados neste navegador.",
  discard: "Descartar",
  removeTitle: (name: string | null) => (name ? `Tirar ${name} da folha?` : "Tirar o funcionário removido da folha?"),
  removeBody: "As linhas digitadas dele serão descartadas.",
  removeConfirm: "Tirar da folha",
  jobTitleMissing: "Informe o cargo dos funcionários incluídos nesta correção.",
  invalidCount: (count: number) => (count === 1 ? "Há 1 campo para corrigir." : `Há ${count} campos para corrigir.`),
};

export type Correction = { runId: string; baseNumber: number };

const API_ERRORS: ApiErrorOptions<RunFormInput> = {
  codes: {
    conflict: "none",
    run_changed: "none",
    run_exists: "none",
    invalid: "none",
    rubric_inactive: "none",
    rubric_not_found: "none",
    employee_not_found: "none",
    payroll_overflow: "none",
  },
};

const PROVISION_TYPES: readonly RunType[] = ["vacation", "thirteenth_first", "thirteenth_second"];

function apiPath(field: string): string {
  return field.replace(/\[(\d+)\]/g, ".$1");
}

function countErrors(errors: object): number {
  let count = 0;
  for (const [key, value] of Object.entries(errors)) {
    if (key === "ref" || typeof value !== "object" || value === null) continue;
    if ("message" in value && typeof value.message === "string" && "type" in value) count += 1;
    else count += countErrors(value);
  }
  return count;
}

function hasReported(reported: RunFormInput["reported"]): TotalsData | null {
  const { earnings, deductions, net } = reported;
  if (typeof earnings !== "number" || typeof deductions !== "number" || typeof net !== "number") return null;
  return { earnings, deductions, net };
}

function ReviewFigures({ derived, reported }: { derived: TotalsData; reported: TotalsData | null }) {
  const rows = [
    ["Proventos", "earnings"],
    ["Descontos", "deductions"],
    ["Líquido", "net"],
  ] as const;
  return (
    <dl className="grid gap-3 sm:grid-cols-3">
      {rows.map(([label, key]) => (
        <div key={key} className="flex flex-col gap-1 rounded-lg border p-3">
          <dt className="text-sm text-muted-foreground">{label}</dt>
          <dd className="flex flex-col tabular-nums">
            <span>
              {RUN_FORM_TEXTS.derived}: <Money value={derived[key]} />
            </span>
            {reported ? (
              <span className="text-sm text-muted-foreground">
                {RUN_FORM_TEXTS.accountant}: <Money value={reported[key]} />
              </span>
            ) : null}
          </dd>
        </div>
      ))}
    </dl>
  );
}

function RunFormConfirmations({
  askReload,
  onAskReload,
  onReload,
  askDiscard,
  onAskDiscard,
  correcting,
  onDiscard,
  removingName,
  onRemovingChange,
  onRemove,
}: {
  askReload: boolean;
  onAskReload: (open: boolean) => void;
  onReload: () => Promise<void>;
  askDiscard: boolean;
  onAskDiscard: (open: boolean) => void;
  correcting: boolean;
  onDiscard: () => void;
  removingName: string | null | undefined;
  onRemovingChange: (open: boolean) => void;
  onRemove: () => void;
}) {
  return (
    <>
      <ConfirmDialog
        open={askReload}
        onOpenChange={onAskReload}
        variant="default"
        title={RUN_FORM_TEXTS.reloadTitle}
        description={RUN_FORM_TEXTS.reloadBody}
        cancelLabel={RUN_FORM_TEXTS.back}
        confirmLabel={RUN_FORM_TEXTS.reload}
        onConfirm={onReload}
      />
      <ConfirmDialog
        open={askDiscard}
        onOpenChange={onAskDiscard}
        title={RUN_FORM_TEXTS.discardTitle(correcting)}
        description={RUN_FORM_TEXTS.discardBody}
        cancelLabel={RUN_FORM_TEXTS.back}
        confirmLabel={RUN_FORM_TEXTS.discard}
        onConfirm={onDiscard}
      />
      <ConfirmDialog
        open={removingName !== undefined}
        onOpenChange={onRemovingChange}
        title={RUN_FORM_TEXTS.removeTitle(removingName ?? null)}
        description={RUN_FORM_TEXTS.removeBody}
        cancelLabel={RUN_FORM_TEXTS.back}
        confirmLabel={RUN_FORM_TEXTS.removeConfirm}
        onConfirm={onRemove}
      />
    </>
  );
}

export function RunForm({
  defaults,
  correction,
  rubrics,
  natureOf,
  onReload,
}: {
  defaults: RunFormInput;
  correction: Correction | null;
  rubrics: readonly RubricOption[];
  natureOf: (rubricId: string) => RubricNature | null;
  onReload: () => Promise<void>;
}) {
  const router = useRouter();
  const record = useRecordRun();
  const correct = useCorrectRun();
  const correcting = correction !== null;
  const form = useForm<RunFormInput, unknown, RunFormValues>({
    resolver: zodResolver(
      runSchema({
        correcting,
        baseEmployeeIds: correcting ? defaults.employees.map((employee) => employee.employee_id ?? "") : [],
      }),
    ),
    mode: "onTouched",
    defaultValues: defaults,
  });
  const employees = useFieldArray({ control: form.control, name: "employees" });
  const competence = useWatch({ control: form.control, name: "competence" });
  const runType = useWatch({ control: form.control, name: "run_type" }) as RunType;
  const employeeInputs = useWatch({ control: form.control, name: "employees" });
  const reportedInput = useWatch({ control: form.control, name: "reported" });
  const draft = useDraftDefaults(competenceDate(competence), runType);
  const [runExists, setRunExists] = useState<{ message: string; runId: string | null } | null>(null);
  const [changed, setChanged] = useState<string | null>(null);
  const [askReload, setAskReload] = useState(false);
  const [askDiscard, setAskDiscard] = useState(false);
  const [removing, setRemoving] = useState<number | null>(null);
  const invalidCount = countErrors(form.formState.errors);

  const derived = sumTotals(employeeInputs.map((employee) => totalsOf(employee.lines, natureOf)));
  const reported = hasReported(reportedInput);
  const matches = reported
    ? reported.earnings === derived.earnings && reported.deductions === derived.deductions && reported.net === derived.net
    : null;
  const month = formatCompetence(competenceDate(competence));
  const chosen = new Set(employeeInputs.map((employee) => employee.employee_id).filter(Boolean));
  const candidatesFor = (index: number) =>
    (draft.data ?? []).filter(
      (candidate) => candidate.employee_id === employeeInputs[index]?.employee_id || !chosen.has(candidate.employee_id),
    );

  const onSubmit = async (values: RunFormValues) => {
    setRunExists(null);
    setChanged(null);
    const people = values.employees.map(employeeBody);
    try {
      if (correction) {
        const run = await correct.mutateAsync({
          id: correction.runId,
          body: { base_number: correction.baseNumber, reason: values.reason, reported: values.reported, employees: people },
        });
        notify.success(RUN_FORM_TEXTS.corrected(formatCompetence(run.competence), run.current_number));
        router.push(runPath(correction.runId));
      } else {
        const run = await record.mutateAsync({
          competence: competenceDate(values.competence),
          run_type: values.run_type,
          label: LABELLED_TYPES.includes(values.run_type) ? values.label : null,
          reported: values.reported,
          employees: people,
        });
        notify.success(RUN_FORM_TEXTS.recorded(formatCompetence(run.competence)));
        router.push(runPath(run.id));
      }
    } catch (error) {
      if (isConflict(error)) {
        setChanged(isApiError(error) ? error.message : "");
      } else if (isApiError(error) && error.code === "run_exists") {
        const runId = typeof error.details.run_id === "string" ? error.details.run_id : null;
        setRunExists({
          message: RUN_FORM_TEXTS.runExists(RUN_TYPE_LABELS[values.run_type], formatCompetence(competenceDate(values.competence))),
          runId,
        });
      } else if (isApiError(error) && error.status === 422 && error.field === "job_title") {
        form.setError(FORM_ALERT_ERROR, { type: error.code, message: RUN_FORM_TEXTS.jobTitleMissing });
      } else if (isApiError(error) && error.status === 422) {
        if (error.field) form.setError(apiPath(error.field) as never, { type: error.code, message: error.message });
        else form.setError(FORM_ALERT_ERROR, { type: error.code, message: error.message });
      }
      throw error;
    }
  };

  const cancel = () => {
    if (form.formState.isDirty) setAskDiscard(true);
    else router.push(correction ? runPath(correction.runId) : PAYROLL_PATH);
  };

  return (
    <Form
      form={form}
      onSubmit={onSubmit}
      apiErrors={API_ERRORS}
      className="gap-8 pb-28"
    >
      {changed !== null ? (
        <ConflictAlert
          title={RUN_FORM_TEXTS.changedTitle}
          message={changed}
          actionLabel={RELOAD_RUN_LABEL}
          refreshing={false}
          onRefresh={() => setAskReload(true)}
        >
          <p className="text-sm">{RUN_FORM_TEXTS.changedNote}</p>
          {correction ? (
            <Link href={runPath(correction.runId)} target="_blank" rel="noopener" className="text-sm underline underline-offset-4">
              {RUN_FORM_TEXTS.seeCurrent}
            </Link>
          ) : null}
        </ConflictAlert>
      ) : null}
      <section aria-labelledby="run-section-1" className="flex flex-col gap-4">
        <h2 id="run-section-1" className="text-lg font-semibold">
          1 {RUN_FORM_TEXTS.sectionRun}
        </h2>
        {runExists ? (
          <Alert variant="destructive" role="alert">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription className="flex flex-col items-start gap-2">
              <p>{runExists.message}</p>
              {runExists.runId ? (
                <Link href={runPath(runExists.runId)} className="underline underline-offset-4">
                  {RUN_FORM_TEXTS.openRun}
                </Link>
              ) : null}
            </AlertDescription>
          </Alert>
        ) : null}
        {correcting ? (
          <LabeledValueList>
            <LabeledValue label="Competência" value={month} />
            <LabeledValue label="Tipo da folha" value={RUN_TYPE_LABELS[runType]} />
            <LabeledValue label="Origem" value={RUN_FORM_TEXTS.source} />
          </LabeledValueList>
        ) : (
          <div className="grid gap-4 md:grid-cols-3">
            <FormField
              control={form.control}
              name="competence"
              label="Competência"
              description={RUN_FORM_TEXTS.competenceHelp}
              render={({ field, controlProps }) => (
                <MonthInput {...controlProps} ref={field.ref} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
              )}
            />
            <FormField
              control={form.control}
              name="run_type"
              label="Tipo da folha"
              description={PROVISION_TYPES.includes(runType) ? RUN_FORM_TEXTS.provisionsHelp : RUN_FORM_TEXTS.runTypeHelp}
              render={({ field, controlProps }) => (
                <Select
                  value={field.value}
                  onValueChange={field.onChange}
                  onOpenChange={(open) => {
                    if (!open) field.onBlur();
                  }}
                >
                  <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
                    <SelectValue>{RUN_TYPE_LABELS[field.value as RunType]}</SelectValue>
                  </SelectTrigger>
                  <SelectContent position="popper" align="start">
                    {RUN_TYPES.map((type) => (
                      <SelectItem key={type} value={type}>
                        {RUN_TYPE_LABELS[type]}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              )}
            />
            <LabeledValueList>
              <LabeledValue label="Origem" value={RUN_FORM_TEXTS.source} className="sm:flex sm:flex-col sm:items-start" />
            </LabeledValueList>
          </div>
        )}
        {!correcting && LABELLED_TYPES.includes(runType) ? (
          <FormField
            control={form.control}
            name="label"
            label="Identificação da folha"
            description={RUN_FORM_TEXTS.labelHelp}
            render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" maxLength={120} />}
          />
        ) : null}
        <FieldSet className="gap-3">
          <FieldLegend variant="label">{RUN_FORM_TEXTS.reportedLegend}</FieldLegend>
          <FieldDescription>{RUN_FORM_TEXTS.reportedHelp}</FieldDescription>
          <div className="grid gap-3 sm:grid-cols-3">
            {(
              [
                ["earnings", "Proventos do contador"],
                ["deductions", "Descontos do contador"],
                ["net", "Líquido do contador"],
              ] as const
            ).map(([name, label]) => (
              <FormField
                key={name}
                control={form.control}
                name={`reported.${name}`}
                label={label}
                render={({ field, controlProps }) => (
                  <MoneyInput {...controlProps} ref={field.ref} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
                )}
              />
            ))}
          </div>
        </FieldSet>
        {correcting ? (
          <FormField
            control={form.control}
            name="reason"
            label="Motivo da correção"
            description={RUN_FORM_TEXTS.reasonHelp}
            render={({ field, controlProps }) => (
              <div className="flex flex-col gap-1">
                <Textarea {...controlProps} {...field} rows={2} maxLength={REASON_MAX} />
                <span className="self-end text-sm text-muted-foreground tabular-nums" aria-hidden="true">
                  {field.value.length}/{REASON_MAX}
                </span>
              </div>
            )}
          />
        ) : null}
      </section>
      <section aria-labelledby="run-section-2" className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 id="run-section-2" className="text-lg font-semibold">
            2 {RUN_FORM_TEXTS.sectionEmployees}
          </h2>
          <Button type="button" variant="outline" className="max-md:h-11" onClick={() => employees.append(blankEmployee())}>
            <Plus aria-hidden="true" />
            {RUN_FORM_TEXTS.addEmployee}
          </Button>
        </div>
        {form.formState.errors.employees?.root?.message ?? form.formState.errors.employees?.message ? (
          <p className="text-sm text-destructive">{RUN_MESSAGES.employees}</p>
        ) : null}
        {employees.fields.map((item, index) => (
          <RunEmployeeBlock
            key={item.id}
            form={form}
            index={index}
            employee={employeeInputs[index] ?? item}
            candidates={candidatesFor(index)}
            rubrics={rubrics}
            natureOf={natureOf}
            onRemove={() => {
              const lines = employeeInputs[index]?.lines ?? [];
              if (lines.some((line) => line.rubric_id || typeof line.amount === "number")) setRemoving(index);
              else employees.remove(index);
            }}
          />
        ))}
      </section>
      <section aria-labelledby="run-section-3" className="flex flex-col gap-4">
        <h2 id="run-section-3" className="text-lg font-semibold">
          3 {RUN_FORM_TEXTS.sectionReview}
        </h2>
        {invalidCount > 0 && form.formState.submitCount > 0 ? (
          <Alert variant="destructive">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>{RUN_FORM_TEXTS.invalidCount(invalidCount)}</AlertDescription>
          </Alert>
        ) : null}
        <ReviewFigures derived={derived} reported={reported} />
        {matches === null ? null : (
          <div className="flex flex-col items-start gap-2">
            <TotalsBadge status={matches ? "matches" : "differs"} />
            {matches ? null : (
              <Alert variant="warning">
                <TriangleAlert aria-hidden="true" />
                <AlertDescription>{RUN_FORM_TEXTS.differs}</AlertDescription>
              </Alert>
            )}
          </div>
        )}
        {correction ? (
          <Alert variant="info">
            <Info aria-hidden="true" />
            <AlertTitle className="sr-only">{RUN_FORM_TEXTS.sectionReview}</AlertTitle>
            <AlertDescription>
              {RUN_FORM_TEXTS.nextVersion(correction.baseNumber + 1, month, correction.baseNumber)}
            </AlertDescription>
          </Alert>
        ) : null}
      </section>
      <div className="fixed inset-x-0 bottom-0 z-10 border-t bg-background p-3">
        <div className="mx-auto flex max-w-screen-xl flex-wrap items-center justify-end gap-3">
          <p className="mr-auto flex flex-wrap items-center gap-x-3 text-sm tabular-nums">
            <span className="max-md:hidden">
              Proventos <Money value={derived.earnings} />
            </span>
            <span className="max-md:hidden">
              Descontos <Money value={derived.deductions} />
            </span>
            <span>
              Líquido <Money value={derived.net} />
            </span>
            <span className="max-md:hidden">{RUN_FORM_TEXTS.employeesCount(employees.fields.length)}</span>
            {matches === null ? null : <TotalsBadge status={matches ? "matches" : "differs"} />}
          </p>
          <Button type="button" variant="outline" className="max-md:h-11" onClick={cancel}>
            {RUN_FORM_TEXTS.cancel}
          </Button>
          <SubmitButton pendingLabel={RUN_FORM_TEXTS.pending} className="max-md:h-11">
            {correcting ? RUN_FORM_TEXTS.submitCorrection : RUN_FORM_TEXTS.submitNew}
          </SubmitButton>
        </div>
      </div>
      <RunFormConfirmations
        askReload={askReload}
        onAskReload={setAskReload}
        onReload={async () => {
          await onReload();
          setChanged(null);
        }}
        askDiscard={askDiscard}
        onAskDiscard={setAskDiscard}
        correcting={correcting}
        onDiscard={() => router.push(correction ? runPath(correction.runId) : PAYROLL_PATH)}
        removingName={
          removing === null ? undefined : employeeInputs[removing]?.employee_purged ? null : (employeeInputs[removing]?.employee_name ?? "o funcionário")
        }
        onRemovingChange={(open) => {
          if (!open) setRemoving(null);
        }}
        onRemove={() => {
          if (removing !== null) employees.remove(removing);
        }}
      />
    </Form>
  );
}
