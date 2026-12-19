"use client";

import type { Control, FieldValues, Path } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { Textarea } from "@/components/ui/textarea";

import { REASON_MAX, characterCount, missingCharacters, oneParagraph } from "../schemas/not-charged-schema";

export function NotChargedReasonField<TFieldValues extends FieldValues, TTransformed>({
  control,
  name,
  label,
  helper,
  value,
  touched,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  name: Path<TFieldValues>;
  label: string;
  helper: string;
  value: string;
  touched: boolean;
}) {
  const missing = touched ? missingCharacters(value) : null;
  return (
    <FormField
      control={control}
      name={name}
      label={label}
      description={missing ?? helper}
      note={<span className="block text-right tabular-nums">{`${characterCount(value)}/${REASON_MAX}`}</span>}
      render={({ field, controlProps }) => (
        <Textarea
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value}
          onBlur={field.onBlur}
          rows={3}
          maxLength={REASON_MAX}
          autoComplete="off"
          className="min-h-20 resize-none"
          onChange={(event) => field.onChange(oneParagraph(event.target.value))}
          onKeyDown={(event) => {
            if (event.key === "Enter") event.preventDefault();
          }}
        />
      )}
    />
  );
}
