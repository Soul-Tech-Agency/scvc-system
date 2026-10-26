"use client";

import { useId, type ReactNode } from "react";
import { Controller, type Control, type FieldPath, type FieldValues } from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { cn } from "@/lib/utils";

export type RadioFieldOption = { value: string; label: string };

function ChoiceOption({
  value,
  label,
  invalid,
  describedBy,
}: {
  value: string;
  label: ReactNode;
  invalid: boolean;
  describedBy?: string;
}) {
  const id = useId();
  return (
    <label
      htmlFor={id}
      className="flex min-h-11 cursor-pointer items-center gap-3 rounded-lg border border-input px-3 py-2 transition-colors has-data-checked:border-primary has-data-checked:bg-accent has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring has-[:focus-visible]:ring-offset-2 has-[:focus-visible]:ring-offset-background md:min-h-10"
    >
      <RadioGroupItem id={id} value={value} aria-invalid={invalid || undefined} aria-describedby={describedBy} />
      <span className="text-sm font-medium">{label}</span>
    </label>
  );
}

export function RadioField<TFieldValues extends FieldValues, TName extends FieldPath<TFieldValues>, TTransformed>({
  control,
  name,
  legend,
  options,
  description,
  onValueChange,
  className,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  name: TName;
  legend: string;
  options: readonly RadioFieldOption[];
  description?: ReactNode;
  onValueChange?: (value: string) => void;
  className?: string;
}) {
  const id = useId();
  const errorId = `${id}-error`;
  const descriptionId = `${id}-description`;
  return (
    <Controller
      control={control}
      name={name}
      render={({ field, fieldState }) => {
        const message = fieldState.error?.message;
        const describedBy =
          [message ? errorId : null, description ? descriptionId : null].filter(Boolean).join(" ") || undefined;
        return (
          <FieldSet data-invalid={message ? true : undefined} className="gap-0">
            <FieldLegend variant="label">{legend}</FieldLegend>
            <RadioGroup
              ref={field.ref}
              name={field.name}
              value={typeof field.value === "string" ? field.value : ""}
              onValueChange={(value) => {
                field.onChange(value);
                field.onBlur();
                onValueChange?.(value);
              }}
              className={cn("flex flex-col gap-2 md:flex-row md:flex-wrap", className)}
            >
              {options.map((option) => (
                <ChoiceOption
                  key={option.value}
                  value={option.value}
                  label={option.label}
                  invalid={Boolean(message)}
                  describedBy={describedBy}
                />
              ))}
            </RadioGroup>
            {message ? (
              <div className="mt-2">
                <FieldErrorMessage id={errorId} message={message} />
              </div>
            ) : null}
            {description ? (
              <FieldDescription id={descriptionId} className="mt-2">
                {description}
              </FieldDescription>
            ) : null}
          </FieldSet>
        );
      }}
    />
  );
}
