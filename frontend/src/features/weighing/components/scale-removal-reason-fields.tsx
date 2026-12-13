"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId } from "react";
import { Controller, useForm, useWatch, type UseFormReturn } from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { isApiError } from "@/lib/api/api-error";

import type { ScaleRemoval } from "../api/scale-removals";
import { DELETION_REASONS, deletionReasonLabel } from "../lib/scale-removal";
import { reasonLength } from "../schemas/reason-schema";
import {
  NOTE_MAX_LENGTH,
  SCALE_REMOVAL_REASON_MESSAGES,
  scaleRemovalReasonSchema,
  type ScaleRemovalReasonFormInput,
  type ScaleRemovalReasonFormValues,
} from "../schemas/scale-removal-reason-schema";

export type ScaleRemovalReasonForm = UseFormReturn<
  ScaleRemovalReasonFormInput,
  unknown,
  ScaleRemovalReasonFormValues
>;

export function reasonDefaults(removal: ScaleRemoval | null): ScaleRemovalReasonFormInput {
  const reason = removal?.reason;
  return {
    reason: reason && reason !== "redone" ? reason : "",
    note: removal?.reason === "other" ? (removal.reason_note ?? "") : "",
  };
}

export function useScaleRemovalReasonForm(removal: ScaleRemoval | null): ScaleRemovalReasonForm {
  return useForm<ScaleRemovalReasonFormInput, unknown, ScaleRemovalReasonFormValues>({
    resolver: zodResolver(scaleRemovalReasonSchema),
    mode: "onSubmit",
    defaultValues: reasonDefaults(removal),
  });
}

export function applyReasonError(form: ScaleRemovalReasonForm, error: unknown): boolean {
  if (!isApiError(error)) return false;
  if (error.code === "scale_removal_reason_required") {
    form.setError("reason", { type: error.code, message: SCALE_REMOVAL_REASON_MESSAGES.required }, { shouldFocus: true });
    return true;
  }
  if (error.code === "invalid" && (error.field === "reason" || error.field === "note")) {
    form.setError(error.field, { type: error.code, message: error.message }, { shouldFocus: true });
    return true;
  }
  return false;
}

export function ScaleRemovalReasonFields({
  form,
  label,
  current,
  author,
}: {
  form: ScaleRemovalReasonForm;
  label: string;
  current: ScaleRemoval["reason"] | null;
  author?: string | null;
}) {
  const id = useId();
  const reasonId = `${id}-reason`;
  const noteId = `${id}-note`;
  const reason = useWatch({ control: form.control, name: "reason" });
  const note = useWatch({ control: form.control, name: "note" }) ?? "";
  const reasonError = form.formState.errors.reason?.message;
  const noteError = form.formState.errors.note?.message;
  const other = reason === "other";
  const noteLength = reasonLength(note);

  return (
    <div className="flex flex-col gap-4">
      <Field data-invalid={reasonError ? true : undefined}>
        <FieldLabel htmlFor={reasonId}>{label}</FieldLabel>
        <Controller
          control={form.control}
          name="reason"
          render={({ field }) => (
            <Select
              value={field.value}
              onValueChange={(next) => {
                field.onChange(next);
                form.clearErrors();
              }}
            >
              <SelectTrigger
                id={reasonId}
                ref={field.ref}
                onBlur={field.onBlur}
                className="w-full max-md:h-11"
                aria-invalid={reasonError ? true : undefined}
                aria-describedby={reasonError ? `${reasonId}-error` : author ? `${reasonId}-author` : undefined}
              >
                <SelectValue placeholder="Escolha o motivo" />
              </SelectTrigger>
              <SelectContent>
                {current === "redone" ? (
                  <SelectItem value="redone" disabled>
                    {deletionReasonLabel("redone")}
                  </SelectItem>
                ) : null}
                {DELETION_REASONS.map((option) => (
                  <SelectItem key={option.value} value={option.value}>
                    {option.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        />
        {reasonError ? <FieldErrorMessage id={`${reasonId}-error`} message={reasonError} /> : null}
        {author && !reasonError ? (
          <FieldDescription id={`${reasonId}-author`}>{author}</FieldDescription>
        ) : null}
      </Field>
      <p aria-live="polite" className="sr-only">
        {other ? "Campo Explique o motivo, obrigatório" : ""}
      </p>
      {other ? (
        <Field data-invalid={noteError ? true : undefined}>
          <FieldLabel htmlFor={noteId}>Explique o motivo</FieldLabel>
          <Textarea
            {...form.register("note")}
            id={noteId}
            rows={3}
            maxLength={NOTE_MAX_LENGTH}
            autoComplete="off"
            aria-invalid={noteError ? true : undefined}
            aria-describedby={`${noteId}-count${noteError ? ` ${noteId}-error` : ""}`}
            className="min-h-11 max-md:text-base"
          />
          <p className="text-right text-sm text-muted-foreground tabular-nums">
            <span aria-hidden="true">{`${noteLength}/${NOTE_MAX_LENGTH}`}</span>
            <span id={`${noteId}-count`} aria-live="off" className="sr-only">
              {`${noteLength} de ${NOTE_MAX_LENGTH} caracteres`}
            </span>
          </p>
          {noteError ? <FieldErrorMessage id={`${noteId}-error`} message={noteError} /> : null}
        </Field>
      ) : null}
    </div>
  );
}
