"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useForm } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { FormField } from "@/components/shared/form-field";
import { PendingButton } from "@/components/shared/pending-button";
import { TwoStepDialog, type DialogStep } from "@/components/shared/two-step-dialog";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useMembers, useRemoveMember, useTerminateEmployee, type Employee } from "../api/employees";
import { firstName, isDayLaborer, nameOf } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { todayIn } from "../lib/time";
import { terminateSchema, type TerminateInput, type TerminateValues } from "../schemas/staff-schemas";
import { ProblemAlert, problemOf, type Problem } from "./dialog-parts";

export const TERMINATED_TOAST = "Funcionário desligado.";

function TerminateFlow({
  employee,
  open,
  onOpenChange,
  onGone,
  onRefresh,
}: {
  employee: Employee;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onGone: () => void;
  onRefresh: () => void;
}) {
  const isOwner = useIsOwner();
  const canReadMembers = useCan("member:read");
  const canDeleteMembers = useCan("member:delete");
  const canRemove = isOwner || (canReadMembers && canDeleteMembers);
  const members = useMembers({ enabled: canRemove && employee.user_id !== null });
  const terminate = useTerminateEmployee(employee.id);
  const removeMember = useRemoveMember();
  const [step, setStep] = useState<DialogStep>(1);
  const [savedOn, setSavedOn] = useState<string | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const keep = useRef<HTMLButtonElement>(null);
  const name = nameOf(employee);
  const dayLaborer = isDayLaborer(employee);
  const form = useForm<TerminateInput, unknown, TerminateValues>({
    resolver: zodResolver(terminateSchema),
    mode: "onTouched",
    defaultValues: { terminated_on: todayIn() },
  });
  const member = members.data?.find((item) => item.user_id === employee.user_id) ?? null;

  useEffect(() => {
    if (step === 2) keep.current?.focus();
  }, [step]);

  const close = (toast = TERMINATED_TOAST) => {
    notify.success(toast);
    onOpenChange(false);
  };

  const changeOpen = (next: boolean) => {
    if (terminate.isPending || removeMember.isPending) return;
    if (!next && step === 2) return close();
    onOpenChange(next);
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
    setSavedOn(terminated_on);
    if (!saved.user_id || saved.user_is_member !== true || !canRemove) return close();
    const list = members.data ?? (await members.refetch()).data ?? [];
    const linked = list.find((item) => item.user_id === saved.user_id);
    if (linked?.role === "owner") return close(`${TERMINATED_TOAST} ${name} é dono da companhia e continua com o acesso.`);
    if (!linked) return close();
    setStep(2);
  });

  const removeAccess = async () => {
    if (!member) return;
    setProblem(null);
    try {
      await removeMember.mutateAsync(member.id);
    } catch (error) {
      if (isApiError(error) && isHandledByTheShell(error)) return;
      setProblem(problemOf(error));
      return;
    }
    close("Funcionário desligado. Acesso removido.");
  };

  const savedText = savedOn ? formatCalendarDate(savedOn) : "";
  const stillWorking = savedOn !== null && savedOn >= todayIn();

  if (step === 2) {
    return (
      <TwoStepDialog
        open={open}
        onOpenChange={changeOpen}
        step={2}
        title={`Remover o acesso de ${firstName(name)} à companhia?`}
        description={`${firstName(name)} foi desligado em ${savedText}. Sem o acesso, ele deixa de abrir o sistema. A conta dele continua existindo.`}
        footer={
          <>
            <Button
              ref={keep}
              type="button"
              variant="outline"
              className="max-sm:h-11"
              disabled={removeMember.isPending}
              onClick={() => close()}
            >
              Manter o acesso
            </Button>
            <PendingButton
              type="button"
              variant={problem ? "default" : "destructive"}
              pending={removeMember.isPending}
              pendingLabel="Removendo…"
              className="max-sm:h-11"
              onClick={() => void removeAccess()}
            >
              {problem ? "Tentar de novo" : "Remover o acesso"}
            </PendingButton>
          </>
        }
      >
        {stillWorking ? (
          <Alert variant="warning">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>
              {`Ele ainda trabalha até ${savedText}. Sem o acesso, ele não registra o ponto nem vê o que é dele.`}
            </AlertDescription>
          </Alert>
        ) : null}
        {problem ? <ProblemAlert problem={problem} /> : null}
      </TwoStepDialog>
    );
  }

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
    </TwoStepDialog>
  );
}

export function EmployeeTerminateDialog({
  employee,
  open,
  onOpenChange,
  onGone,
  onRefresh,
}: {
  employee: Employee | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onGone: () => void;
  onRefresh: () => void;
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
    />
  );
}
