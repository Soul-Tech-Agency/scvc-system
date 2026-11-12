"use client";

import { useId } from "react";
import { Controller, useFormContext, useWatch } from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { Field, FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup } from "@/components/ui/radio-group";

import { PERSON_KINDS, type PartnerInput } from "../schemas/partner-schema";
import { PARTNER_INCOMPLETE_TEXTS } from "./partner-labels";
import { RadioChoice } from "./radio-choice";

const KIND_LABELS = {
  individual: PARTNER_INCOMPLETE_TEXTS.individual,
  company: PARTNER_INCOMPLETE_TEXTS.company,
} as const;

export function isDocumentEmpty(value: string | undefined): boolean {
  return (value ?? "").trim() === "";
}

export function PartnerPersonKindField() {
  const { control } = useFormContext<PartnerInput>();
  const document = useWatch({ control, name: "document" });
  const errorId = useId();
  if (!isDocumentEmpty(document)) return null;
  return (
    <Controller
      control={control}
      name="person_kind"
      render={({ field, fieldState }) => {
        const message = fieldState.error?.message;
        return (
          <FieldSet
            data-invalid={message ? true : undefined}
            aria-describedby={message ? errorId : undefined}
            className="gap-0"
          >
            <FieldLegend variant="label">{PARTNER_INCOMPLETE_TEXTS.personKindLegend}</FieldLegend>
            <RadioGroup
              ref={field.ref}
              name={field.name}
              value={field.value ?? ""}
              onValueChange={(value) => {
                field.onChange(value);
                field.onBlur();
              }}
              className="gap-2"
            >
              {PERSON_KINDS.map((kind) => (
                <RadioChoice
                  key={kind}
                  value={kind}
                  label={KIND_LABELS[kind]}
                  invalid={Boolean(message)}
                  showCheck
                />
              ))}
            </RadioGroup>
            {message ? (
              <Field className="mt-2">
                <FieldErrorMessage id={errorId} message={message} />
              </Field>
            ) : null}
          </FieldSet>
        );
      }}
    />
  );
}
