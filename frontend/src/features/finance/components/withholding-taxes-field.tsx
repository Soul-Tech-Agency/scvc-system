"use client";

import { useId } from "react";
import { Controller, type Control, type FieldPath, type FieldValues } from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { Checkbox } from "@/components/ui/checkbox";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { cn } from "@/lib/utils";

import { withholdingLabel, type WithholdingChoice, type WithholdingOption } from "../lib/withholdings";

export const WITHHOLDING_FIELD_TEXTS = {
  legend: "Impostos retidos nesta compra",
};

function choicesOf(options: readonly WithholdingOption[], ids: ReadonlySet<string>): WithholdingChoice[] {
  return options
    .filter((option) => ids.has(option.tax_id))
    .map(({ tax_id, name, rate }) => ({ tax_id, name, rate }));
}

function TaxOption({
  option,
  checked,
  invalid,
  errorId,
  inputRef,
  onCheckedChange,
}: {
  option: WithholdingOption;
  checked: boolean;
  invalid: boolean;
  errorId: string;
  inputRef?: (element: HTMLButtonElement | null) => void;
  onCheckedChange: (checked: boolean) => void;
}) {
  const id = useId();
  const lineId = `${id}-line`;
  const describedBy = [option.line ? lineId : null, invalid ? errorId : null].filter(Boolean).join(" ");
  return (
    <div className="flex min-h-11 items-start gap-3 py-1 md:min-h-9">
      <Checkbox
        id={id}
        ref={inputRef}
        checked={checked}
        aria-invalid={invalid || undefined}
        aria-describedby={describedBy || undefined}
        onCheckedChange={(next) => onCheckedChange(next === true)}
        className="mt-0.5"
      />
      <div className="flex min-w-0 flex-col gap-0.5">
        <label htmlFor={id} className="cursor-pointer text-sm font-medium wrap-anywhere">
          {withholdingLabel(option.name, option.rate)}
        </label>
        {option.line ? (
          <p id={lineId} className="text-sm text-muted-foreground">
            {option.line}
          </p>
        ) : null}
      </div>
    </div>
  );
}

export function WithholdingTaxesField<
  TFieldValues extends FieldValues,
  TName extends FieldPath<TFieldValues>,
  TTransformed = TFieldValues,
>({
  control,
  name,
  options,
  legend = WITHHOLDING_FIELD_TEXTS.legend,
  hideLegend = false,
  onToggle,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  name: TName;
  options: readonly WithholdingOption[];
  legend?: string;
  hideLegend?: boolean;
  onToggle?: () => void;
}) {
  const errorId = useId();
  return (
    <Controller
      control={control}
      name={name}
      render={({ field, fieldState }) => {
        const value: readonly WithholdingChoice[] = Array.isArray(field.value) ? field.value : [];
        const ids = new Set(value.map((choice) => choice.tax_id));
        const message = fieldState.error?.message;
        const invalid = Boolean(message);
        const toggle = (taxId: string, checked: boolean) => {
          const next = new Set(ids);
          if (checked) next.add(taxId);
          else next.delete(taxId);
          field.onChange(choicesOf(options, next));
          field.onBlur();
          onToggle?.();
        };
        return (
          <FieldSet data-invalid={invalid || undefined} className="min-w-0 gap-1">
            <FieldLegend variant="label" className={cn("mb-1", hideLegend && "sr-only")}>
              {legend}
            </FieldLegend>
            {options.map((option, index) => (
              <TaxOption
                key={option.tax_id}
                option={option}
                checked={ids.has(option.tax_id)}
                invalid={invalid}
                errorId={errorId}
                inputRef={index === 0 ? field.ref : undefined}
                onCheckedChange={(checked) => toggle(option.tax_id, checked)}
              />
            ))}
            {message ? (
              <div className="mt-1">
                <FieldErrorMessage id={errorId} message={message} />
              </div>
            ) : null}
          </FieldSet>
        );
      }}
    />
  );
}
