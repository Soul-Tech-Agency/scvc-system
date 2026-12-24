"use client";

import type { ControllerRenderProps, FieldValues } from "react-hook-form";

import type { FieldControlProps } from "@/components/shared/form-field";
import { DateInput } from "@/components/shared/date-input";
import { MoneyInput } from "@/components/shared/money-input";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import type { NumberFieldValue } from "@/lib/form-schemas";

import type { DocumentLimits, FreeField } from "../../api/types";
import { thousands } from "../../lib/texts";

export function maxCharsOf(field: FreeField, limits: DocumentLimits): number {
  return field.max_chars ?? (field.type === "long_text" ? limits.long_text_max_chars.default : limits.short_text_max_chars.default);
}

export function counterText(field: FreeField, value: unknown, limits: DocumentLimits): string | null {
  if (field.type !== "short_text" && field.type !== "long_text") return null;
  const max = maxCharsOf(field, limits);
  const count = Array.from(typeof value === "string" ? value : "").length;
  if (field.type === "short_text" && count < max * 0.8) return null;
  return `${thousands(count)}/${thousands(max)}`;
}

export function FreeFieldInput({
  field,
  input,
  controlProps,
  last,
}: {
  field: FreeField;
  input: ControllerRenderProps<FieldValues, string>;
  controlProps: FieldControlProps;
  last: boolean;
}) {
  const { value, onChange, ...rest } = input;
  const enterKeyHint = last ? "done" : "next";
  const text = typeof value === "string" ? value : "";
  if (field.type === "long_text") {
    return <Textarea {...controlProps} {...rest} rows={4} value={text} onChange={(event) => onChange(event.target.value)} enterKeyHint={enterKeyHint} />;
  }
  if (field.type === "money") {
    return <MoneyInput {...controlProps} {...rest} value={value as NumberFieldValue} onChange={onChange} enterKeyHint={enterKeyHint} className="max-md:h-11" />;
  }
  if (field.type === "date") {
    return <DateInput {...controlProps} {...rest} value={text} onChange={onChange} enterKeyHint={enterKeyHint} className="max-md:h-11" />;
  }
  return (
    <Input
      {...controlProps}
      {...rest}
      value={text}
      inputMode={field.type === "number" ? "decimal" : "text"}
      autoComplete="off"
      enterKeyHint={enterKeyHint}
      onChange={(event) => onChange(field.type === "short_text" ? event.target.value.replace(/\s*[\r\n]+\s*/g, " ") : event.target.value)}
      className="max-md:h-11"
    />
  );
}
