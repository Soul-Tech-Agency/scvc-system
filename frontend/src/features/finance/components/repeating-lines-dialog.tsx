"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { useFieldArray, useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { LoadingState } from "@/components/shared/loading-state";
import { MoneyInput } from "@/components/shared/money-input";
import { MonthInput } from "@/components/shared/month-input";
import { PercentInput } from "@/components/shared/percent-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import {
  useRepeatingSalaryLines,
  useSetRepeatingSalaryLines,
  type EmployeePayment,
  type RepeatingSalaryLines,
} from "../api/employee-payments";
import { REMOVED_EMPLOYEE_LABEL } from "../lib/employee-payments";
import { SALARY_LINE_KINDS, SALARY_LINE_KIND_LABELS, isSalaryLineKind, repeatingLinesOf } from "../lib/salary-lines";
import {
  VALUE_KINDS,
  VALUE_KIND_LABELS,
  repeatingLinesSchema,
  type RepeatingLinesInput,
  type RepeatingLinesValues,
} from "../schemas/repeating-lines-schema";
import { MAX_SALARY_LINES, SALARY_LINE_TEXT_MAX } from "../schemas/salary-lines-schema";

export const REPEATING_LINES_TEXTS = {
  title: "Acréscimos e descontos de todo mês",
  hint: "Digite os valores e percentuais que o contador passou. O sistema não sugere imposto nem percentual.",
  firstMonth: "Vale a partir de",
  firstMonthHint: "Substitui o que estava marcado para este mês e para os seguintes. Salário que já tem pagamento não muda.",
  empty: "Nada se repete a partir deste mês.",
  add: "Adicionar linha",
  remove: (number: number) => `Remover a linha ${number}`,
  save: "Salvar",
  saving: "Salvando…",
  saved: "Acréscimos e descontos de todo mês salvos.",
  changed: "Outra pessoa mudou estes dados, e nada do que você digitou foi salvo. Confira os de agora e digite de novo.",
};

const API_ERRORS: ApiErrorOptions<RepeatingLinesInput> = {
  codes: { salary_deductions_exceed: "alert", partner_not_employee: "alert" },
  fields: { first_month: "firstMonth" },
};

type RepeatingLinesDialogProps = {
  employee: Pick<EmployeePayment, "employee_id" | "employee_name">;
  month: string;
  onClose: () => void;
};

export function RepeatingLinesDialog({ employee, month, onClose }: RepeatingLinesDialogProps) {
  const returnFocus = useReturnFocus();
  const stored = useRepeatingSalaryLines(employee.employee_id);
  const [changed, setChanged] = useState(false);
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent
        className="sm:max-w-4xl"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{REPEATING_LINES_TEXTS.title}</DialogTitle>
          <DialogDescription className="wrap-anywhere">
            {`${employee.employee_name ?? REMOVED_EMPLOYEE_LABEL}. ${REPEATING_LINES_TEXTS.hint}`}
          </DialogDescription>
        </DialogHeader>
        {changed ? (
          <Alert variant="destructive" role="alert">
            <CircleAlert aria-hidden="true" />
            <AlertDescription>{REPEATING_LINES_TEXTS.changed}</AlertDescription>
          </Alert>
        ) : null}
        {stored.data ? (
          <RepeatingLinesForm
            key={stored.data.version}
            stored={stored.data}
            month={month}
            onClose={onClose}
            onChanged={() => setChanged(true)}
          />
        ) : stored.isPending ? (
          <LoadingState rows={2} mobileRows={2} />
        ) : (
          <ErrorAlert message={errorMessage(stored.error)} onRetry={() => void stored.refetch()} />
        )}
      </DialogContent>
    </Dialog>
  );
}

function RepeatingLinesForm({
  stored,
  month,
  onClose,
  onChanged,
}: {
  stored: RepeatingSalaryLines;
  month: string;
  onClose: () => void;
  onChanged: () => void;
}) {
  const save = useSetRepeatingSalaryLines(stored.employee_id);
  const form = useForm<RepeatingLinesInput, unknown, RepeatingLinesValues>({
    resolver: zodResolver(repeatingLinesSchema),
    mode: "onTouched",
    defaultValues: {
      firstMonth: month,
      lines: repeatingLinesOf(stored.periods, month).map((line) => ({
        name: line.name,
        kind: isSalaryLineKind(line.kind) ? line.kind : "deduct",
        valueKind: line.rate === null ? "amount" : "rate",
        amount: line.amount,
        rate: line.rate,
        lastMonth: line.last_month ?? "",
        notes: line.notes ?? "",
      })),
    },
  });
  const { fields, append, remove } = useFieldArray({ control: form.control, name: "lines" });
  const lines = useWatch({ control: form.control, name: "lines" });

  return (
    <Form
      form={form}
      onSubmit={async (values) => {
        try {
          await save.mutateAsync({ ...values, version: stored.version });
        } catch (error) {
          if (!isApiError(error) || error.code !== "conflict") throw error;
          onChanged();
          return;
        }
        notify.success(REPEATING_LINES_TEXTS.saved);
        onClose();
      }}
      apiErrors={API_ERRORS}
      warnOnLeave={false}
      className="gap-4"
    >
      <FormField
        control={form.control}
        name="firstMonth"
        label={REPEATING_LINES_TEXTS.firstMonth}
        description={REPEATING_LINES_TEXTS.firstMonthHint}
        render={({ field, controlProps }) => <MonthInput {...controlProps} {...field} className="max-md:h-11 sm:max-w-60" />}
      />
      {fields.length === 0 ? (
        <p className="text-sm text-muted-foreground">{REPEATING_LINES_TEXTS.empty}</p>
      ) : (
        <ul aria-label={REPEATING_LINES_TEXTS.title} className="flex flex-col gap-4">
          {fields.map((item, index) => {
            const number = index + 1;
            return (
              <li key={item.id} className="grid grid-cols-2 items-start gap-2 border-b pb-4 last:border-b-0 md:grid-cols-4">
                <FormField
                  control={form.control}
                  name={`lines.${index}.name`}
                  label={`Nome ${number}`}
                  render={({ field, controlProps }) => (
                    <Input {...controlProps} {...field} maxLength={SALARY_LINE_TEXT_MAX} autoComplete="off" className="max-md:h-11" />
                  )}
                />
                <FormField
                  control={form.control}
                  name={`lines.${index}.kind`}
                  label={`Soma ou desconta ${number}`}
                  render={({ field, controlProps }) => (
                    <Select value={field.value} onValueChange={field.onChange}>
                      <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent position="popper" align="start">
                        {SALARY_LINE_KINDS.map((kind) => (
                          <SelectItem key={kind} value={kind}>
                            {SALARY_LINE_KIND_LABELS[kind]}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  )}
                />
                <FormField
                  control={form.control}
                  name={`lines.${index}.valueKind`}
                  label={`Como calcular ${number}`}
                  render={({ field, controlProps }) => (
                    <Select value={field.value} onValueChange={field.onChange}>
                      <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent position="popper" align="start">
                        {VALUE_KINDS.map((kind) => (
                          <SelectItem key={kind} value={kind}>
                            {VALUE_KIND_LABELS[kind]}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  )}
                />
                {lines[index]?.valueKind === "rate" ? (
                  <FormField
                    key="rate"
                    control={form.control}
                    name={`lines.${index}.rate`}
                    label={`Percentual ${number}`}
                    render={({ field, controlProps }) => <PercentInput {...controlProps} {...field} className="max-md:h-11" />}
                  />
                ) : (
                  <FormField
                    key="amount"
                    control={form.control}
                    name={`lines.${index}.amount`}
                    label={`Valor ${number}`}
                    render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} className="max-md:h-11" />}
                  />
                )}
                <FormField
                  control={form.control}
                  name={`lines.${index}.lastMonth`}
                  label={`Último mês ${number}`}
                  optional
                  render={({ field, controlProps }) => (
                    <MonthInput {...controlProps} {...field} value={field.value ?? ""} className="max-md:h-11" />
                  )}
                />
                <FormField
                  control={form.control}
                  name={`lines.${index}.notes`}
                  label={`Observação ${number}`}
                  optional
                  className="md:col-span-2"
                  render={({ field, controlProps }) => (
                    <Input {...controlProps} {...field} maxLength={SALARY_LINE_TEXT_MAX} autoComplete="off" className="max-md:h-11" />
                  )}
                />
                <Button
                  type="button"
                  variant="ghost"
                  size="icon"
                  className="size-11 md:mt-[1.375rem] md:size-9"
                  aria-label={REPEATING_LINES_TEXTS.remove(number)}
                  onClick={() => remove(index)}
                >
                  <Trash2 aria-hidden="true" />
                </Button>
              </li>
            );
          })}
        </ul>
      )}
      <Button
        type="button"
        variant="outline"
        className="self-start"
        disabled={fields.length >= MAX_SALARY_LINES}
        onClick={() =>
          append({ name: "", kind: "deduct", valueKind: "amount", amount: null, rate: null, lastMonth: "", notes: "" })
        }
      >
        <Plus aria-hidden="true" />
        {REPEATING_LINES_TEXTS.add}
      </Button>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={REPEATING_LINES_TEXTS.saving}>{REPEATING_LINES_TEXTS.save}</SubmitButton>
      </DialogFooter>
    </Form>
  );
}
