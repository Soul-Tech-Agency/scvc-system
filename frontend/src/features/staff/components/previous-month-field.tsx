"use client";

import type { Control, FieldValues, Path } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup } from "@/components/ui/radio-group";
import { formatCalendarDate } from "@/lib/formatters";

import { previousMonthQuestion, severalMonths, type PreviousMonth } from "../lib/previous-month";
import { monthText } from "../lib/salary";
import { RadioChoice } from "./radio-choice";
import { InfoAlert } from "./salary-fields";

export function PreviousMonthField<T extends { previous_month_paid: "paid" | "unpaid" } & FieldValues, O>({
  control,
  month,
}: {
  control: Control<T, unknown, O>;
  month: PreviousMonth;
}) {
  const label = previousMonthQuestion(month);
  const several = severalMonths(month);
  return (
    <FormField
      control={control}
      name={"previous_month_paid" as Path<T>}
      label={label}
      hideLabel
      render={({ field }) => (
        <FieldSet className="gap-2">
          <FieldLegend variant="label">{label}</FieldLegend>
          <RadioGroup
            ref={field.ref}
            name={field.name}
            value={String(field.value)}
            onValueChange={field.onChange}
            className="grid gap-2 sm:grid-cols-2"
          >
            <RadioChoice value="paid" label="Já foi pago" description={several ? "Nada é lançado para esses meses." : "Nada é lançado para esse mês."} />
            <RadioChoice value="unpaid" label="Ainda não foi pago" description={several ? "Entram em Contas a pagar como vencidos." : "Entra em Contas a pagar como vencido."} />
          </RadioGroup>
          {field.value === "paid" ? (
            <InfoAlert>
              {several
                ? `Os salários de ${monthText(month.since_reference_month)} a ${monthText(month.reference_month)} venceram até ${formatCalendarDate(month.due_on)} e serão tratados como já pagos. Se ainda não foram pagos, marque acima antes de salvar.`
                : `O salário de ${monthText(month.reference_month)} venceu em ${formatCalendarDate(month.due_on)} e será tratado como já pago. Se ainda não foi pago, marque acima antes de salvar.`}
            </InfoAlert>
          ) : null}
        </FieldSet>
      )}
    />
  );
}
