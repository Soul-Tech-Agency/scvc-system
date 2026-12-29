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
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { cn } from "@/lib/utils";

export type RadioFieldOption = {
  value: string;
  label: string;
  description?: string;
  icon?: LucideIcon;
  disabled?: boolean;
};

export function ChoiceOption({
  option,
  invalid,
  describedBy,
  className,
}: {
  option: RadioFieldOption;
  invalid?: boolean;
  describedBy?: string;
  className?: string;
}) {
  const id = useId();
  const labelId = `${id}-label`;
  const descriptionId = `${id}-description`;
  const Icon = option.icon;
  const ids = [option.description ? descriptionId : null, describedBy].filter(Boolean).join(" ");
  return (
    <label
      htmlFor={id}
      className={cn(
        "flex min-h-11 cursor-pointer items-center gap-3 rounded-lg border border-input px-3 py-2 transition-colors has-data-checked:border-primary has-data-checked:bg-accent has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring has-[:focus-visible]:ring-offset-2 has-[:focus-visible]:ring-offset-background has-disabled:cursor-not-allowed has-disabled:opacity-60",
        className,
      )}
    >
      <RadioGroupItem
        id={id}
        value={option.value}
        disabled={option.disabled}
        aria-labelledby={option.description ? labelId : undefined}
        aria-invalid={invalid || undefined}
        aria-describedby={ids || undefined}
      />
      {Icon ? <Icon aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" /> : null}
      <span className="flex min-w-0 flex-col">
        <span id={labelId} className="text-sm font-medium wrap-anywhere">
          {option.label}
        </span>
        {option.description ? (
          <span id={descriptionId} className="text-sm text-muted-foreground">
            {option.description}
          </span>
        ) : null}
      </span>
    </label>
  );
}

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
  inline = false,
  onValueChange,
  className,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  name: TName;
  legend: string;
  options: readonly RadioFieldOption[];
  description?: ReactNode;
  note?: ReactNode;
  inline?: boolean;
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
          <FieldSet data-invalid={message ? true : undefined} className="min-w-0 gap-0">
            <FieldLegend variant="label">{legend}</FieldLegend>
            <RadioGroup
              ref={(node: HTMLDivElement | null) =>
                field.ref(
                  node && {
                    focus: () =>
                      (
                        node.querySelector<HTMLElement>('[role="radio"][aria-checked="true"]') ??
                        node.querySelector<HTMLElement>('[role="radio"]:not(:disabled)')
                      )?.focus(),
                  },
                )
              }
              name={field.name}
              value={typeof field.value === "string" ? field.value : ""}
              onValueChange={(value) => {
                field.onChange(value);
                field.onBlur();
                onValueChange?.(value);
              }}
              className={cn(inline ? "flex flex-col gap-2 md:flex-row md:flex-wrap" : "gap-2", className)}
            >
              {options.map((option) => (
                <ChoiceOption
                  key={option.value}
                  option={option}
                  className={inline ? "md:min-h-10" : undefined}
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
              <div id={noteId} className="mt-2 text-sm text-muted-foreground">
                {note}
              </div>
            ) : null}
          </FieldSet>
        );
      }}
    />
  );
}
