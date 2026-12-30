"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { ErrorAlert } from "@/components/shared/error-state";
import { FormField } from "@/components/shared/form-field";
import { PendingButton } from "@/components/shared/pending-button";
import { TwoStepDialog } from "@/components/shared/two-step-dialog";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup } from "@/components/ui/radio-group";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { addMonths, currentMonthInBrasilia } from "@/lib/month";
import { notify } from "@/lib/notify";

import { useChangeEmployeeKind, type Employee, type EmploymentKind } from "../api/employees";
import { salaryKeys } from "../api/keys";
import { usePreviousMonthCheck, useSalaryPreview, type SalaryPreviewParams } from "../api/salary";
import { KIND_LABELS, firstName, nameOf } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { PREVIEW_FAILED_TEXT, UNANSWERED_CODE } from "../lib/previous-month";
import { hasFixedSalary, paidNoteText, previewDatesText, proportionalNoteText, salaryIsSet } from "../lib/salary";
import { useSalaryAccess } from "../lib/salary-access";
import { addDays, todayIn } from "../lib/time";
import { changeKindSchema, type ChangeKindInput, type ChangeKindValues } from "../schemas/staff-schemas";
import { ProblemAlert, problemOf, type Problem } from "./dialog-parts";
import { PreviousMonthField } from "./previous-month-field";
import { RadioChoice } from "./radio-choice";
import { InfoAlert, SalaryFields } from "./salary-fields";

const FORM = "change-kind";
const CALENDAR_DATE = /^\d{4}-\d{2}-\d{2}$/;
const KINDS: readonly EmploymentKind[] = ["registered", "contractor", "day_laborer"];
const KIND_NOTES: Readonly<Record<EmploymentKind, string>> = {
  registered: "CLT, com salário no 5º dia útil.",
  contractor: "Recebe pela empresa dele, com salário em um dia fixo.",
  day_laborer: "Recebe por dia trabalhado.",
};
const FIELDS = ["kind", "starts_on", "salary", "pay_day", "salary_category_id"] as const;

type EmployeeChangeKindDialogProps = {
  employee: Employee;
  onClose: () => void;
  onRefresh: () => void;
  onChanged: (employee: Employee) => void;
};

export function kindsToChange(current: EmploymentKind, canSetSalary: boolean): EmploymentKind[] {
  return KINDS.filter((kind) => kind !== current && (canSetSalary || !hasFixedSalary(kind)));
}

export function EmployeeChangeKindDialog(props: EmployeeChangeKindDialogProps) {
  return <ChangeKindFlow key={props.employee.id} {...props} />;
}

function ChangeKindFlow({ employee, onClose, onRefresh, onChanged }: EmployeeChangeKindDialogProps) {
  const companyId = useActiveCompany()?.company.id;
  const queryClient = useQueryClient();
  const change = useChangeEmployeeKind(employee.id, companyId);
  const { canSee, canSet } = useSalaryAccess();
  const [problem, setProblem] = useState<Problem | null>(null);
  const kinds = kindsToChange(employee.kind, canSet);
  const salaried = hasFixedSalary(employee.kind) && (!canSee || salaryIsSet(employee));
  const form = useForm<ChangeKindInput, unknown, ChangeKindValues>({
    resolver: zodResolver(changeKindSchema),
    mode: "onTouched",
    defaultValues: {
      kind: kinds[0],
      starts_on: salaried ? `${addMonths(currentMonthInBrasilia(), 1)}-01` : todayIn(),
      salary: employee.salary,
      pay_day: "",
      salary_category_id: employee.salary_category_id ?? "",
      previous_month_paid: "paid",
    },
  });
  const [kind, startsOn, salary, payDay, previousMonthPaid] = useWatch({
    control: form.control,
    name: ["kind", "starts_on", "salary", "pay_day", "previous_month_paid"],
  });
  const validDate = CALENDAR_DATE.test(startsOn);
  const previewParams: SalaryPreviewParams | null =
    validDate && (kind === "registered" || (kind === "contractor" && payDay !== ""))
      ? {
          kind,
          admitted_on: startsOn,
          partner_id: employee.partner_id,
          ...(kind === "contractor" ? { pay_day: Number(payDay) } : {}),
          ...(previousMonthPaid === "unpaid" ? { previous_month_paid: false } : {}),
        }
      : null;
  const preview = useSalaryPreview(previewParams, companyId);
  const checkPreviousMonth = usePreviousMonthCheck(companyId);
  const shown = previewParams ? preview.data : undefined;
  const proportional = proportionalNoteText(shown?.months ?? [], typeof salary === "number" ? salary : null);
  const name = nameOf(employee);
  const close = () => {
    if (!change.isPending) onClose();
  };

  const submit = form.handleSubmit(async (values) => {
    setProblem(null);
    let saved: Employee;
    try {
      const asked = previewParams !== null && (await checkPreviousMonth(previewParams, preview.data));
      saved = await change.mutateAsync({
        kind: values.kind,
        starts_on: values.starts_on,
        ...(values.salary !== null ? { salary: values.salary } : {}),
        ...(values.pay_day !== null ? { pay_day: values.pay_day } : {}),
        ...(values.salary_category_id ? { salary_category_id: values.salary_category_id } : {}),
        ...(asked ? { previous_month_paid: values.previous_month_paid === "paid" } : {}),
      });
    } catch (error) {
      if (isNotFound(error)) {
        onClose();
        onRefresh();
        return;
      }
      if (isApiError(error) && isHandledByTheShell(error)) return;
      const field = isApiError(error) && error.code === "invalid" ? FIELDS.find((item) => item === error.field) : undefined;
      if (isApiError(error) && field) {
        form.setError(field, { type: "api", message: error.message }, { shouldFocus: true });
        return;
      }
      if (isApiError(error) && error.code === UNANSWERED_CODE) {
        void queryClient.invalidateQueries({ queryKey: salaryKeys.preview(previewParams) });
      }
      setProblem(problemOf(error));
      return;
    }
    notify.success(`${firstName(name)} é ${KIND_LABELS[saved.kind]} a partir de ${formatCalendarDate(saved.admitted_on)}.`);
    onChanged(saved);
  });

  return (
    <TwoStepDialog
      open
      onOpenChange={close}
      step={1}
      title={`Mudar o tipo de ${name}`}
      description={`Hoje: ${KIND_LABELS[employee.kind]}. O cadastro atual termina na véspera e outro começa no dia escolhido, com a mesma conta e o mesmo acesso. O ponto e os pagamentos ficam no cadastro em que foram feitos.`}
      footer={
        <>
          <Button type="button" variant="outline" disabled={change.isPending} onClick={close}>
            Cancelar
          </Button>
          <PendingButton type="submit" form={FORM} pending={change.isPending} pendingLabel="Mudando…">
            Mudar tipo
          </PendingButton>
        </>
      }
    >
      {problem ? (
        <ProblemAlert
          problem={problem}
          onRefresh={() => {
            onClose();
            onRefresh();
          }}
        />
      ) : null}
      <form id={FORM} noValidate onSubmit={(event) => void submit(event)}>
        <fieldset disabled={change.isPending} className="flex flex-col gap-4">
          <FormField
            control={form.control}
            name="kind"
            label="Novo tipo"
            hideLabel
            render={({ field }) => (
              <FieldSet className="gap-2">
                <FieldLegend variant="label">Novo tipo</FieldLegend>
                <RadioGroup ref={field.ref} name={field.name} value={field.value} onValueChange={field.onChange} className="grid gap-2">
                  {kinds.map((item) => (
                    <RadioChoice key={item} value={item} label={KIND_LABELS[item]} description={KIND_NOTES[item]} />
                  ))}
                </RadioGroup>
              </FieldSet>
            )}
          />
          <FormField
            control={form.control}
            name="starts_on"
            label="A partir de"
            description={
              salaried
                ? "Quem já tem salário muda no dia 1º de um mês, para o mês não ser pago duas vezes."
                : "O primeiro dia no novo tipo. Precisa ser depois do último ponto registrado."
            }
            note={
              validDate ? (
                <span aria-live="polite">{`O cadastro atual termina em ${formatCalendarDate(addDays(startsOn, -1))}.`}</span>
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
          {salaried ? (
            <InfoAlert>
              Os salários já lançados desse mês em diante são cancelados. O que foi digitado só para esses meses precisa ser
              digitado de novo. O que está em “Todo mês” continua valendo: confira se ainda serve para o novo tipo.
            </InfoAlert>
          ) : null}
          {kind !== "day_laborer" ? (
            <SalaryFields
              control={form.control}
              kind={kind}
              afterSalary={proportional ? <InfoAlert>{proportional}</InfoAlert> : null}
            />
          ) : null}
          {shown?.previous_month ? <PreviousMonthField control={form.control} month={shown.previous_month} /> : null}
          {previewParams && preview.isError ? (
            <ErrorAlert message={PREVIEW_FAILED_TEXT} onRetry={() => void preview.refetch()} />
          ) : null}
          {shown && shown.months.length > 0 ? (
            <p className="text-sm text-muted-foreground">
              {`Vencimentos: ${previewDatesText(shown.months)}.`}
              {shown.paid_reference_month ? ` ${paidNoteText(shown.paid_reference_month)}` : ""}
            </p>
          ) : null}
        </fieldset>
      </form>
    </TwoStepDialog>
  );
}
