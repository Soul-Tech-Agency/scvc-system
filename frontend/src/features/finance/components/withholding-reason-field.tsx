"use client";

import type { Control, FieldPath, FieldValues } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { Input } from "@/components/ui/input";

import { WITHHOLDING_REASON_TEXTS } from "../lib/withholdings";

export function WithholdingReasonField<
  TFieldValues extends FieldValues,
  TName extends FieldPath<TFieldValues>,
  TTransformed = TFieldValues,
>({
  control,
  name,
  label,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  name: TName;
  label: string;
}) {
  return (
    <FormField
      control={control}
      name={name}
      label={label}
      description={WITHHOLDING_REASON_TEXTS.help}
      render={({ field, controlProps }) => (
        <Input {...controlProps} {...field} autoComplete="off" />
      )}
    />
  );
}
