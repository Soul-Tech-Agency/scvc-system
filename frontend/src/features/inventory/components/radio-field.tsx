"use client";

import type { LucideIcon } from "lucide-react";
import { useId, type ReactNode } from "react";
import {
  Controller,
  type Control,
  type FieldPath,
  type FieldValues,
} from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup } from "@/components/ui/radio-group";
import { cn } from "@/lib/utils";

import { ChoiceOption } from "./choice-option";

export type RadioFieldOption = {
  value: string;
  label: string;
  icon?: LucideIcon;
  disabled?: boolean;
};

export function RadioField<
  TFieldValues extends FieldValues,
  TName extends FieldPath<TFieldValues>,
  TTransformed = TFieldValues,
>({
  control,
  name,
  legend,
  options,
  description,
  note,
  onValueChange,
  className,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  name: TName;
  legend: string;
  options: readonly RadioFieldOption[];
  description?: ReactNode;
  note?: ReactNode;
  onValueChange?: (value: string) => void;
  className?: string;
}) {
  const id = useId();
  const descriptionId = `${id}-description`;
  const errorId = `${id}-error`;
  const noteId = `${id}-note`;
  return (
    <Controller
      control={control}
      name={name}
      render={({ field, fieldState }) => {
        const message = fieldState.error?.message;
        const describedBy =
          [message ? errorId : null, description ? descriptionId : null, note ? noteId : null]
            .filter(Boolean)
            .join(" ") || undefined;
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
              className={cn("gap-2", className)}
            >
              {options.map((option) => (
                <ChoiceOption
                  key={option.value}
                  value={option.value}
                  label={option.label}
                  icon={option.icon}
                  disabled={option.disabled}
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
            {note ? (
              <FieldDescription id={noteId} className="mt-2">
                {note}
              </FieldDescription>
            ) : null}
          </FieldSet>
        );
      }}
    />
  );
}
