"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { PendingButton } from "@/components/shared/pending-button";
import { TwoStepDialog } from "@/components/shared/two-step-dialog";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useEditSalaryLaunchAmount, type Employee } from "../api/employees";
import type { SalaryLaunch } from "../api/salary";
import { firstName, nameOf } from "../lib/labels";
import { monthText } from "../lib/salary";
import { launchAmountSchema, type LaunchAmountInput, type LaunchAmountValues } from "../schemas/staff-schemas";
import { ProblemAlert, problemOf, type Problem } from "./dialog-parts";

type LaunchAmountDialogProps = {
  employee: Employee;
  launch: SalaryLaunch;
  onClose: () => void;
};

export function LaunchAmountDialog(props: LaunchAmountDialogProps) {
  return <LaunchAmountFlow key={props.launch.id} {...props} />;
}

function LaunchAmountFlow({ employee, launch, onClose }: LaunchAmountDialogProps) {
  const edit = useEditSalaryLaunchAmount(employee.id, useActiveCompany()?.company.id);
  const [problem, setProblem] = useState<Problem | null>(null);
  const month = monthText(launch.reference_month);
  const form = useForm<LaunchAmountInput, unknown, LaunchAmountValues>({
    resolver: zodResolver(launchAmountSchema),
    mode: "onTouched",
    defaultValues: { amount: launch.amount, reason: "" },
  });
  const close = () => {
    if (!edit.isPending) onClose();
  };

  const submit = form.handleSubmit(async ({ amount, reason }) => {
    setProblem(null);
    if (amount === launch.amount) {
      form.setError("amount", { type: "same", message: "Informe um valor diferente do atual." }, { shouldFocus: true });
      return;
    }
    try {
      await edit.mutateAsync({ launchId: launch.id, amount, reason });
    } catch (error) {
      if (isApiError(error) && isHandledByTheShell(error)) return;
      if (isApiError(error) && error.code === "invalid" && (error.field === "amount" || error.field === "reason")) {
        form.setError(error.field, { type: "api", message: error.message }, { shouldFocus: true });
        return;
      }
      setProblem(problemOf(error));
      return;
    }
    notify.success(`Salário de ${month} alterado para ${formatMoney(amount)}.`);
    onClose();
  });

  return (
    <TwoStepDialog
      open
      onOpenChange={close}
      step={1}
      title={`Alterar o valor de ${month}`}
      description={`Muda só este mês de ${firstName(nameOf(employee))}, hoje em ${formatMoney(launch.amount)}. Depois de editado, o mês não acompanha mais as alterações do salário.`}
      footer={
        <>
          <Button type="button" variant="outline" disabled={edit.isPending} onClick={close}>
            Cancelar
          </Button>
          <PendingButton type="submit" form={`amount-${launch.id}`} pending={edit.isPending} pendingLabel="Salvando…">
            Salvar
          </PendingButton>
        </>
      }
    >
      {problem ? <ProblemAlert problem={{ ...problem, refresh: false }} /> : null}
      <form id={`amount-${launch.id}`} noValidate onSubmit={(event) => void submit(event)}>
        <fieldset disabled={edit.isPending} className="flex flex-col gap-4">
          <FormField
            control={form.control}
            name="amount"
            label="Novo valor"
            render={({ field, controlProps }) => (
              <MoneyInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value as never}
                onChange={field.onChange}
                onBlur={field.onBlur}
              />
            )}
          />
          <FormField
            control={form.control}
            name="reason"
            label="Motivo"
            render={({ field, controlProps }) => (
              <Textarea {...controlProps} {...field} rows={2} className="max-md:text-base" />
            )}
          />
        </fieldset>
      </form>
    </TwoStepDialog>
  );
}
