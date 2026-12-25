"use client";

import { Plus } from "lucide-react";
import { useFieldArray, type Control } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { MonthInput } from "@/components/shared/month-input";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { Button } from "@/components/ui/button";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";

import { CARD_TEXTS } from "../lib/card-texts";
import { MAX_OPENING_BILLS, type CardFormInput, type CardFormValues } from "../schemas/card-schema";

type FieldsProps = { control: Control<CardFormInput, unknown, CardFormValues> };

function DayField({ control, name, label }: FieldsProps & { name: "closing_day" | "due_day"; label: string }) {
  return (
    <FormField
      control={control}
      name={name}
      label={label}
      render={({ field, controlProps }) => (
        <NumberTextInput
          {...controlProps}
          {...field}
          inputMode="numeric"
          sanitize={(text) => text.replace(/\D/g, "").slice(0, 2)}
          className="tabular-nums md:max-w-32"
        />
      )}
    />
  );
}

export function CreditBillFields({ control, editing }: FieldsProps & { editing: boolean }) {
  return (
    <section aria-labelledby="card-bill-heading" className="flex flex-col gap-4">
      <h2 id="card-bill-heading" className="text-lg font-semibold">
        {CARD_TEXTS.billSection}
      </h2>
      <div className="flex flex-col gap-2">
        <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
          <DayField control={control} name="closing_day" label={CARD_TEXTS.closingDay} />
          <DayField control={control} name="due_day" label={CARD_TEXTS.dueDay} />
        </div>
        {editing ? <p className="text-sm text-muted-foreground">{CARD_TEXTS.daysHelp}</p> : null}
      </div>
      <FormField
        control={control}
        name="limit"
        label={CARD_TEXTS.limit}
        optional
        render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} className="md:w-48" />}
      />
    </section>
  );
}

function OpeningBills({ control }: FieldsProps) {
  const { fields, append, remove } = useFieldArray({ control, name: "opening" });
  return (
    <FieldSet className="min-w-0 gap-3">
      <FieldLegend variant="label" className="mb-0">
        {CARD_TEXTS.opening}
      </FieldLegend>
      <FieldDescription>{CARD_TEXTS.openingHelp}</FieldDescription>
      {fields.map((row, index) => (
        <div
          key={row.id}
          role="group"
          aria-label={`Fatura ${index + 1}`}
          className="flex flex-col gap-3 rounded-lg border p-3 md:flex-row md:items-start"
        >
          <FormField
            control={control}
            name={`opening.${index}.month`}
            label={CARD_TEXTS.openingMonth}
            className="md:w-56"
            render={({ field, controlProps }) => (
              <MonthInput {...controlProps} {...field} sheetTitle={CARD_TEXTS.openingMonth} />
            )}
          />
          <FormField
            control={control}
            name={`opening.${index}.amount`}
            label={CARD_TEXTS.openingAmount}
            note={CARD_TEXTS.openingFinal}
            className="md:flex-1"
            render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} className="md:w-48" />}
          />
          <Button
            type="button"
            variant="ghost"
            aria-label={`Remover a fatura ${index + 1}`}
            className="max-md:h-11 max-md:w-full md:mt-8"
            onClick={() => remove(index)}
          >
            {CARD_TEXTS.removeOpening}
          </Button>
        </div>
      ))}
      {fields.length < MAX_OPENING_BILLS ? (
        <div>
          <Button
            type="button"
            variant="outline"
            className="max-md:h-11 max-md:w-full"
            onClick={() =>
              append({ month: "", amount: null }, { focusName: `opening.${fields.length}.month` })
            }
          >
            <Plus aria-hidden="true" data-icon="inline-start" />
            {CARD_TEXTS.addOpening}
          </Button>
        </div>
      ) : null}
    </FieldSet>
  );
}

export function CreditStartFields({ control }: FieldsProps) {
  return (
    <section aria-labelledby="card-start-heading" className="flex flex-col gap-4">
      <h2 id="card-start-heading" className="text-lg font-semibold">
        {CARD_TEXTS.startSection}
      </h2>
      <FormField
        control={control}
        name="controlled_from"
        label={CARD_TEXTS.controlledFrom}
        description={CARD_TEXTS.controlledFromHelp}
        render={({ field, controlProps }) => <DateInput {...controlProps} {...field} className="md:w-44" />}
      />
      <OpeningBills control={control} />
    </section>
  );
}
