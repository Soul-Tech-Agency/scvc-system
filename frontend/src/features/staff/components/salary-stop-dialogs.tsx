"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { MonthInput } from "@/components/shared/month-input";
import { PendingButton } from "@/components/shared/pending-button";
import { TwoStepDialog } from "@/components/shared/two-step-dialog";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup } from "@/components/ui/radio-group";
import { Textarea } from "@/components/ui/textarea";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { currentMonthInBrasilia, isYearMonth } from "@/lib/month";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";

import { useResumeSalaryLaunches, useStopSalaryLaunches, type Employee } from "../api/employees";
import type { SalaryLaunch } from "../api/salary";
import { firstName, nameOf } from "../lib/labels";
import { monthText } from "../lib/salary";
import { leavingMonths } from "../lib/salary-stops";
import {
  resumeSalarySchema,
  stopSalarySchema,
  type ResumeSalaryInput,
  type ResumeSalaryValues,
  type StopSalaryInput,
  type StopSalaryValues,
} from "../schemas/staff-schemas";
import { ProblemAlert, problemOf, type Problem } from "./dialog-parts";
import { RadioChoice } from "./radio-choice";

const STOP_FORM = "stop-salary";
const RESUME_FORM = "resume-salary";

type StopSalaryDialogProps = {
  employee: Employee;
  launches: SalaryLaunch[];
  hasOlderLaunches: boolean;
  onClose: () => void;
};

export function StopSalaryDialog(props: StopSalaryDialogProps) {
  return <StopSalaryFlow key={props.employee.id} {...props} />;
}

function LeavingMonths({ months, hasOlder }: { months: SalaryLaunch[]; hasOlder: boolean }) {
  return (
    <div role="status" className="flex flex-col gap-1 text-sm">
      {months.length === 0 ? (
        <p>Nenhum mês sem pagamento sai de Contas a pagar.</p>
      ) : (
        <>
          <p>Saem de Contas a pagar:</p>
          <ul className="list-disc pl-5">
            {months.map((launch) => (
              <li key={launch.id} className="tabular-nums">
                {`${monthText(launch.reference_month)}: `}
                <Money value={launch.open_amount ?? launch.amount} />
              </li>
            ))}
          </ul>
        </>
      )}
      {hasOlder ? <p>Os meses mais antigos sem pagamento também saem.</p> : null}
      <p className="text-muted-foreground">Mês com algum pagamento fica como está.</p>
    </div>
  );
}

function StopSalaryFlow({ employee, launches, hasOlderLaunches, onClose }: StopSalaryDialogProps) {
  const stop = useStopSalaryLaunches(employee.id, useActiveCompany()?.company.id);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [today] = useState(() => todayInBrasilia());
  const form = useForm<StopSalaryInput, unknown, StopSalaryValues>({
    resolver: zodResolver(stopSalarySchema),
    mode: "onTouched",
    defaultValues: { month: currentMonthInBrasilia(), scope: "onwards", reason: "" },
  });
  const month = useWatch({ control: form.control, name: "month" });
  const scope = useWatch({ control: form.control, name: "scope" });
  const onlyThisMonth = scope === "only";
  const oldest = launches.reduce<string | null>(
    (first, launch) => (first === null || launch.reference_month < first ? launch.reference_month : first),
    null,
  );
  const close = () => {
    if (!stop.isPending) onClose();
  };

  const submit = form.handleSubmit(async (values) => {
    setProblem(null);
    try {
      await stop.mutateAsync({ month: values.month, only_this_month: values.scope === "only", reason: values.reason });
    } catch (error) {
      if (isApiError(error) && isHandledByTheShell(error)) return;
      if (isApiError(error) && error.code === "invalid" && (error.field === "month" || error.field === "reason")) {
        form.setError(error.field, { type: "api", message: error.message }, { shouldFocus: true });
        return;
      }
      setProblem(problemOf(error));
      return;
    }
    notify.success(
      values.scope === "only"
        ? `Salário de ${monthText(values.month)} parado.`
        : `Salário parado a partir de ${monthText(values.month)}.`,
    );
    onClose();
  });

  return (
    <TwoStepDialog
      open
      onOpenChange={close}
      step={1}
      title="Parar de lançar o salário"
      description={`${firstName(nameOf(employee))} continua ativo, com o acesso e o ponto. O sistema só deixa de lançar o salário.`}
      footer={
        <>
          <Button type="button" variant="outline" disabled={stop.isPending} onClick={close}>
            Cancelar
          </Button>
          <PendingButton type="submit" form={STOP_FORM} pending={stop.isPending} pendingLabel="Parando…">
            Parar de lançar
          </PendingButton>
        </>
      }
    >
      {problem ? <ProblemAlert problem={{ ...problem, refresh: false }} /> : null}
      <form id={STOP_FORM} noValidate onSubmit={(event) => void submit(event)}>
        <fieldset disabled={stop.isPending} className="flex flex-col gap-4">
          <FormField
            control={form.control}
            name="month"
            label="Mês do salário"
            description="O mês trabalhado, não o do vencimento."
            render={({ field, controlProps }) => (
              <MonthInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                className="max-md:h-11"
              />
            )}
          />
          <FormField
            control={form.control}
            name="scope"
            label="Até quando"
            hideLabel
            render={({ field }) => (
              <FieldSet className="gap-2">
                <FieldLegend variant="label">Até quando</FieldLegend>
                <RadioGroup
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onValueChange={field.onChange}
                  className="grid gap-2 sm:grid-cols-2"
                >
                  <RadioChoice value="onwards" label="Deste mês em diante" description="Até você voltar a lançar." />
                  <RadioChoice value="only" label="Só este mês" description="Os outros meses seguem normais." />
                </RadioGroup>
              </FieldSet>
            )}
          />
          <FormField
            control={form.control}
            name="reason"
            label="Motivo"
            description="Não escreva sobre doença ou saúde."
            render={({ field, controlProps }) => (
              <Textarea {...controlProps} {...field} rows={2} className="max-md:text-base" />
            )}
          />
          {isYearMonth(month) ? (
            <LeavingMonths
              months={leavingMonths(launches, { month, onlyThisMonth, today })}
              hasOlder={hasOlderLaunches && oldest !== null && month < oldest}
            />
          ) : null}
        </fieldset>
      </form>
    </TwoStepDialog>
  );
}

type ResumeSalaryDialogProps = { employee: Employee; onClose: () => void };

export function ResumeSalaryDialog(props: ResumeSalaryDialogProps) {
  return <ResumeSalaryFlow key={props.employee.id} {...props} />;
}

function ResumeSalaryFlow({ employee, onClose }: ResumeSalaryDialogProps) {
  const resume = useResumeSalaryLaunches(employee.id, useActiveCompany()?.company.id);
  const [problem, setProblem] = useState<Problem | null>(null);
  const form = useForm<ResumeSalaryInput, unknown, ResumeSalaryValues>({
    resolver: zodResolver(resumeSalarySchema),
    mode: "onTouched",
    defaultValues: { month: currentMonthInBrasilia() },
  });
  const close = () => {
    if (!resume.isPending) onClose();
  };

  const submit = form.handleSubmit(async ({ month }) => {
    setProblem(null);
    try {
      await resume.mutateAsync(month);
    } catch (error) {
      if (isApiError(error) && isHandledByTheShell(error)) return;
      if (isApiError(error) && error.code === "invalid" && error.field === "month") {
        form.setError("month", { type: "api", message: error.message }, { shouldFocus: true });
        return;
      }
      setProblem(problemOf(error));
      return;
    }
    notify.success(`O salário volta a ser lançado a partir de ${monthText(month)}.`);
    onClose();
  });

  return (
    <TwoStepDialog
      open
      onOpenChange={close}
      step={1}
      title="Voltar a lançar o salário"
      description="O sistema volta a lançar a partir do mês escolhido. Os meses parados antes dele não são lançados."
      footer={
        <>
          <Button type="button" variant="outline" disabled={resume.isPending} onClick={close}>
            Cancelar
          </Button>
          <PendingButton type="submit" form={RESUME_FORM} pending={resume.isPending} pendingLabel="Salvando…">
            Voltar a lançar
          </PendingButton>
        </>
      }
    >
      {problem ? <ProblemAlert problem={{ ...problem, refresh: false }} /> : null}
      <form id={RESUME_FORM} noValidate onSubmit={(event) => void submit(event)}>
        <fieldset disabled={resume.isPending} className="flex flex-col gap-4">
          <FormField
            control={form.control}
            name="month"
            label="Primeiro mês do salário"
            description="O mês trabalhado, não o do vencimento."
            render={({ field, controlProps }) => (
              <MonthInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                className="max-md:h-11"
              />
            )}
          />
        </fieldset>
      </form>
    </TwoStepDialog>
  );
}
