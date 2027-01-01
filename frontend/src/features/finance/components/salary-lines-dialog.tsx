"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { useFieldArray, useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { MoneyInput } from "@/components/shared/money-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatYearMonth } from "@/lib/month";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { fetchEmployeePayment, useSetSalaryLines, type EmployeePayment } from "../api/employee-payments";
import { REMOVED_EMPLOYEE_LABEL } from "../lib/employee-payments";
import { shortText } from "../lib/text-limits";
import {
  SALARY_LINE_KINDS,
  SALARY_LINE_KIND_LABELS,
  isSalaryLineKind,
  salaryLineLabel,
  salaryParts,
  signedAmount,
} from "../lib/salary-lines";
import {
  MAX_SALARY_LINES,
  SALARY_LINE_NAME_MAX,
  salaryLinesSchema,
  type SalaryLinesInput,
  type SalaryLinesValues,
} from "../schemas/salary-lines-schema";

export const SALARY_LINES_TEXTS = {
  title: "Acréscimos e descontos",
  hint: "Digite os valores que o contador passou. O sistema não calcula nem sugere imposto.",
  empty: "Nenhum acréscimo ou desconto só deste mês.",
  repeating: "De todo mês",
  add: "Adicionar linha",
  remove: (number: number) => `Remover a linha ${number}`,
  toPay: "A pagar",
  save: "Salvar",
  saving: "Salvando…",
  saved: "Salário do mês atualizado.",
  changed: "Outra pessoa mudou este salário, e nada do que você digitou foi salvo. Confira os valores de agora e digite de novo.",
};

const API_ERRORS: ApiErrorOptions<SalaryLinesInput> = {
  codes: {
    salary_deductions_exceed: "alert",
    title_has_settlements: "alert",
    not_scheduled_salary: "alert",
  },
};

type SalaryLinesDialogProps = { payment: EmployeePayment; onClose: () => void };

export function SalaryLinesDialog({ payment: opened, onClose }: SalaryLinesDialogProps) {
  const [{ payment, changed }, setShown] = useState({ payment: opened, changed: false });
  const returnFocus = useReturnFocus();
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent
        className="sm:max-w-3xl"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{SALARY_LINES_TEXTS.title}</DialogTitle>
          <DialogDescription className="wrap-anywhere">
            {`${payment.employee_name ?? REMOVED_EMPLOYEE_LABEL} · ${formatYearMonth(payment.reference_month)}. ${SALARY_LINES_TEXTS.hint}`}
          </DialogDescription>
        </DialogHeader>
        {changed ? (
          <Alert variant="destructive" role="alert">
            <CircleAlert aria-hidden="true" />
            <AlertDescription>{SALARY_LINES_TEXTS.changed}</AlertDescription>
          </Alert>
        ) : null}
        <SalaryLinesForm key={payment.version} payment={payment} onClose={onClose} onChanged={(fresh) => setShown({ payment: fresh, changed: true })} />
      </DialogContent>
    </Dialog>
  );
}

function SalaryLinesForm({
  payment,
  onClose,
  onChanged,
}: SalaryLinesDialogProps & { onChanged: (payment: EmployeePayment) => void }) {
  const save = useSetSalaryLines(payment.id);
  const form = useForm<SalaryLinesInput, unknown, SalaryLinesValues>({
    resolver: zodResolver(salaryLinesSchema),
    mode: "onTouched",
    defaultValues: {
      lines: payment.salary_lines.filter((line) => !line.repeating).map(({ name, kind, amount, notes }) => ({
        name,
        kind: isSalaryLineKind(kind) ? kind : "add",
        amount,
        notes: notes ?? "",
      })),
    },
  });
  const { fields, append, remove } = useFieldArray({ control: form.control, name: "lines" });
  const lines = useWatch({ control: form.control, name: "lines" });
  const { gross, advances } = salaryParts(payment);
  const repeating = payment.salary_lines.filter((line) => line.repeating);
  const toPay = lines.reduce(
    (total, line) => total + signedAmount({ kind: line.kind, amount: typeof line.amount === "number" ? line.amount : 0 }),
    repeating.reduce((total, line) => total + signedAmount(line), gross - advances),
  );

  return (
    <Form
      form={form}
      onSubmit={async (values) => {
        try {
          await save.mutateAsync({ ...values, version: payment.version });
        } catch (error) {
          if (!isApiError(error) || error.code !== "conflict") throw error;
          onChanged(await fetchEmployeePayment(payment.id));
          return;
        }
        notify.success(SALARY_LINES_TEXTS.saved);
        onClose();
      }}
      apiErrors={API_ERRORS}
      warnOnLeave={false}
      className="gap-4"
    >
      {repeating.length === 0 ? null : (
        <div className="flex flex-col gap-1 text-sm">
          <p className="font-semibold">{SALARY_LINES_TEXTS.repeating}</p>
          <ul aria-label={SALARY_LINES_TEXTS.repeating} className="flex flex-col gap-1">
            {repeating.map((line, index) => (
              <li key={index} className="flex justify-between gap-2">
                <span className="wrap-anywhere">{shortText(salaryLineLabel(line, gross))}</span>
                <Money value={signedAmount(line)} />
              </li>
            ))}
          </ul>
        </div>
      )}
      {fields.length === 0 ? (
        <p className="text-sm text-muted-foreground">{SALARY_LINES_TEXTS.empty}</p>
      ) : (
        <ul aria-label={SALARY_LINES_TEXTS.title} className="flex flex-col gap-4">
          {fields.map((item, index) => {
            const number = index + 1;
            return (
              <li
                key={item.id}
                className="grid grid-cols-2 items-start gap-2 md:grid-cols-[minmax(8rem,1.5fr)_8rem_9rem_minmax(8rem,1.5fr)_auto]"
              >
                <FormField
                  control={form.control}
                  name={`lines.${index}.name`}
                  label={`Nome ${number}`}
                  render={({ field, controlProps }) => (
                    <Input {...controlProps} {...field} maxLength={SALARY_LINE_NAME_MAX} autoComplete="off" className="max-md:h-11" />
                  )}
                />
                <FormField
                  control={form.control}
                  name={`lines.${index}.kind`}
                  label={`Soma ou desconta ${number}`}
                  render={({ field, controlProps }) => (
                    <Select
                      value={field.value}
                      onValueChange={field.onChange}
                      onOpenChange={(open) => {
                        if (!open) field.onBlur();
                      }}
                    >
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
                  name={`lines.${index}.amount`}
                  label={`Valor ${number}`}
                  render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} className="max-md:h-11" />}
                />
                <FormField
                  control={form.control}
                  name={`lines.${index}.notes`}
                  label={`Observação ${number}`}
                  optional
                  render={({ field, controlProps }) => (
                    <Input {...controlProps} {...field} autoComplete="off" className="max-md:h-11" />
                  )}
                />
                <Button
                  type="button"
                  variant="ghost"
                  size="icon"
                  className="size-11 md:mt-[1.375rem] md:size-9"
                  aria-label={SALARY_LINES_TEXTS.remove(number)}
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
        onClick={() => append({ name: "", kind: "deduct", amount: null, notes: "" })}
      >
        <Plus aria-hidden="true" />
        {SALARY_LINES_TEXTS.add}
      </Button>
      <p role="status" className="font-semibold tabular-nums">
        {`${SALARY_LINES_TEXTS.toPay}: `}
        <Money value={toPay} />
      </p>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={SALARY_LINES_TEXTS.saving}>{SALARY_LINES_TEXTS.save}</SubmitButton>
      </DialogFooter>
    </Form>
  );
}
