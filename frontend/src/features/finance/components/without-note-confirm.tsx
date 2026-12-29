"use client";

import { Check } from "lucide-react";
import { useId } from "react";
import { Controller, type Control, type FieldPath, type FieldValues } from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";

import { PRODUCER_NOTE_TEXTS, withoutNoteText } from "../lib/producer-note";

export function WithoutNoteConfirm<
  TFieldValues extends FieldValues,
  TName extends FieldPath<TFieldValues>,
  TTransformed = TFieldValues,
>({
  control,
  name,
  gross,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  name: TName;
  gross: number | null;
}) {
  const id = useId();
  const textId = `${id}-text`;
  const errorId = `${id}-error`;
  return (
    <Controller
      control={control}
      name={name}
      render={({ field, fieldState }) => {
        const confirmed = Boolean(field.value);
        const message = fieldState.error?.message;
        return (
          <div className="flex min-w-0 flex-col items-start gap-3 surface p-3">
            <p id={textId} className="max-w-prose text-sm">
              {withoutNoteText(gross)}
            </p>
            <Button
              ref={field.ref}
              type="button"
              variant={confirmed ? "secondary" : "outline"}
              aria-pressed={confirmed}
              data-invalid={message ? true : undefined}
              aria-describedby={message ? `${errorId} ${textId}` : textId}
              className="h-auto min-h-11 max-w-full py-2 text-left whitespace-normal md:h-auto"
              onClick={() => field.onChange(!confirmed)}
            >
              {confirmed ? <Check aria-hidden="true" /> : null}
              {PRODUCER_NOTE_TEXTS.confirm}
            </Button>
            {message ? <FieldErrorMessage id={errorId} message={message} /> : null}
          </div>
        );
      }}
    />
  );
}
