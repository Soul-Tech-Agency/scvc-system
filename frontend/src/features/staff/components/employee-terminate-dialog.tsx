"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { FormField } from "@/components/shared/form-field";
import { PendingButton } from "@/components/shared/pending-button";
import { TwoStepDialog } from "@/components/shared/two-step-dialog";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useTerminateEmployee, type Employee } from "../api/employees";
import { firstName, isDayLaborer, nameOf } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { TERMINATION_TEXTS, accessLine, hasAccess, isLinkedOwner, terminatedToast } from "../lib/termination";
import { todayIn } from "../lib/time";
import { terminateSchema, type TerminateInput, type TerminateValues } from "../schemas/staff-schemas";
import { ProblemAlert, problemOf, type Problem } from "./dialog-parts";

function TerminateFlow({
  employee,
  open,
  onOpenChange,
  onGone,
  onRefresh,
  onTerminated,
}: {
  employee: Employee;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onGone: () => void;
  onRefresh: () => void;
  onTerminated?: (employee: Employee) => void;
}) {
  const terminate = useTerminateEmployee(employee.id);
  const [problem, setProblem] = useState<Problem | null>(null);
  const name = nameOf(employee);
  const dayLaborer = isDayLaborer(employee);
  const form = useForm<TerminateInput, unknown, TerminateValues>({
    resolver: zodResolver(terminateSchema),
    mode: "onTouched",
    defaultValues: { terminated_on: todayIn() },
  });
  const lastDay = useWatch({ control: form.control, name: "terminated_on" });
  const linkedOwner = isLinkedOwner(employee);

  const changeOpen = (next: boolean) => {
    if (!terminate.isPending) onOpenChange(next);
  };

  const submit = form.handleSubmit(async ({ terminated_on }) => {
    setProblem(null);
    let saved: Employee;
    try {
      saved = await terminate.mutateAsync(terminated_on);
    } catch (error) {
      if (isNotFound(error)) {
        onOpenChange(false);
        onGone();
        return;
      }
      if (isApiError(error) && isHandledByTheShell(error)) return;
      if (isApiError(error) && error.code === "invalid" && error.field === "terminated_on") {
        form.setError("terminated_on", { type: "api", message: error.message }, { shouldFocus: true });
        return;
      }
      setProblem(problemOf(error));
      return;
    }
    notify.success(terminatedToast(saved));
    onOpenChange(false);
    onTerminated?.(saved);
  });

  const admitted = formatCalendarDate(employee.admitted_on);
  return (
    <TwoStepDialog
      open={open}
      onOpenChange={changeOpen}
      step={1}
      title={`Desligar ${name}`}
      description={`Ele continua ativo até o último dia de trabalho. O ponto e os pagamentos dele ficam guardados.${
        dayLaborer ? " Diarista fica ativo nos dias em que não vem. Desligue só quando ele não voltar." : ""
      }`}
      footer={
        <>
          <Button type="button" variant="outline" className="max-sm:h-11" disabled={terminate.isPending} onClick={() => onOpenChange(false)}>
            Cancelar
          </Button>
          <PendingButton
            type="submit"
            form={`terminate-${employee.id}`}
            pending={terminate.isPending}
            pendingLabel="Desligando…"
            className="max-sm:h-11"
          >
            Desligar
          </PendingButton>
        </>
      }
    >
      {problem ? (
        <ProblemAlert
          problem={problem}
          onRefresh={() => {
            onOpenChange(false);
            onRefresh();
          }}
        />
      ) : null}
      <form id={`terminate-${employee.id}`} noValidate onSubmit={(event) => void submit(event)}>
        <fieldset disabled={terminate.isPending}>
          <FormField
            control={form.control}
            name="terminated_on"
            label="Último dia de trabalho"
            description={
              dayLaborer
                ? `Início em ${admitted}. Vai ser registrado (CLT)? Desligue na véspera do registro e cadastre-o de novo como Registrado.`
                : `Admitido em ${admitted}.`
            }
            note={
              hasAccess(employee) && !linkedOwner ? (
                <span aria-live="polite">{accessLine(employee, lastDay, todayIn())}</span>
              ) : undefined
            }
            render={({ field, controlProps }) => (
              <DateInput
                {...controlProps}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                ref={field.ref}
                name={field.name}
                className="max-md:h-11"
              />
            )}
          />
        </fieldset>
      </form>
      {linkedOwner ? (
        <Alert variant="warning">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{TERMINATION_TEXTS.ownerWarning(firstName(name))}</AlertDescription>
        </Alert>
      ) : null}
    </TwoStepDialog>
  );
}

export function EmployeeTerminateDialog({
  employee,
  open,
  onOpenChange,
  onGone,
  onRefresh,
  onTerminated,
}: {
  employee: Employee | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onGone: () => void;
  onRefresh: () => void;
  onTerminated?: (employee: Employee) => void;
}) {
  const [session, setSession] = useState({ open, count: 0 });
  if (session.open !== open) setSession({ open, count: open ? session.count + 1 : session.count });
  if (!employee) return null;
  return (
    <TerminateFlow
      key={`${employee.id}-${session.count}`}
      employee={employee}
      open={open}
      onOpenChange={onOpenChange}
      onGone={onGone}
      onRefresh={onRefresh}
      onTerminated={onTerminated}
    />
  );
}
