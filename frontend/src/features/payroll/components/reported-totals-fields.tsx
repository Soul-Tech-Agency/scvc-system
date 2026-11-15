"use client";

import { useEffect, useId, type ReactNode } from "react";
import { Controller, useFormState, type Control, type FieldPath, type FieldValues } from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { Field, FieldDescription, FieldLabel, FieldLegend, FieldSet } from "@/components/ui/field";
import { afterPointerRelease, watchPointer } from "@/lib/after-pointer-release";
import type { NumberFieldValue } from "@/lib/form-schemas";

type TotalsField<TFieldValues extends FieldValues> = { name: FieldPath<TFieldValues>; label: string };

function messageAt(errors: unknown, name: string): string | undefined {
  let node: unknown = errors;
  for (const part of name.split(".")) {
    if (typeof node !== "object" || node === null) return undefined;
    node = (node as Record<string, unknown>)[part];
  }
  if (typeof node !== "object" || node === null) return undefined;
  const message = (node as { message?: unknown }).message;
  return typeof message === "string" ? message : undefined;
}

export function ReportedTotalsFields<TFieldValues extends FieldValues, TTransformed>({
  control,
  fields,
  groupMessage,
  legend,
  legendVariant,
  description,
  children,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  fields: readonly TotalsField<TFieldValues>[];
  groupMessage: string;
  legend: string;
  legendVariant?: "legend" | "label";
  description: string;
  children?: ReactNode;
}) {
  const id = useId();
  useEffect(() => {
    watchPointer();
  }, []);
  const groupErrorId = `${id}-group-error`;
  const descriptionId = `${id}-description`;
  const { errors } = useFormState({ control, name: fields.map((field) => field.name) });
  const messages = fields.map((field) => messageAt(errors, field.name));
  const groupInvalid = messages.includes(groupMessage);

  return (
    <FieldSet className="gap-3">
      <FieldLegend variant={legendVariant}>{legend}</FieldLegend>
      <FieldDescription id={descriptionId}>{description}</FieldDescription>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        {fields.map((item, index) => {
          const message = messages[index];
          const own = message !== undefined && message !== groupMessage ? message : undefined;
          const inputId = `${id}-${index}`;
          const ownErrorId = `${inputId}-error`;
          const describedBy =
            [message === groupMessage ? groupErrorId : null, own ? ownErrorId : null, message ? null : descriptionId]
              .filter(Boolean)
              .join(" ") || undefined;
          return (
            <Controller
              key={item.name}
              control={control}
              name={item.name}
              render={({ field }) => (
                <Field data-invalid={message ? true : undefined}>
                  <FieldLabel htmlFor={inputId}>{item.label}</FieldLabel>
                  <MoneyInput
                    id={inputId}
                    ref={field.ref}
                    name={field.name}
                    value={field.value as NumberFieldValue}
                    onChange={field.onChange}
                    onBlur={() => afterPointerRelease(field.onBlur)}
                    aria-invalid={message ? true : undefined}
                    aria-describedby={describedBy}
                    aria-required
                  />
                  {own ? <FieldErrorMessage id={ownErrorId} message={own} /> : null}
                </Field>
              )}
            />
          );
        })}
      </div>
      {groupInvalid ? <FieldErrorMessage id={groupErrorId} message={groupMessage} /> : null}
      {children}
    </FieldSet>
  );
}
