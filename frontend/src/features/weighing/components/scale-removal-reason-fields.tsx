"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId } from "react";
import { Controller, useForm, useWatch, type UseFormReturn } from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { isApiError } from "@/lib/api/api-error";

import { oldRedoOf, redosOf } from "../api/scale-changes";
import type { ScaleRemoval } from "../api/scale-removals";
import type { Ticket } from "../api/tickets";
import { DELETION_REASONS, deletionReasonLabel } from "../lib/scale-removal";
import { reasonLength } from "../schemas/reason-schema";
import { TicketCombobox } from "./ticket-combobox";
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

export type ReasonPreset = { reason?: ScaleRemoval["reason"]; redoTicketId?: string | null };

export function reasonDefaults(
  removal: ScaleRemoval | null,
  ticket?: Ticket | null,
  preset?: ReasonPreset,
): ScaleRemovalReasonFormInput {
  const reason = preset?.reason ?? removal?.reason;
  const pair = ticket ? oldRedoOf(ticket) : null;
  return {
    reason: reason ?? "",
    note: reason === "other" ? (removal?.reason_note ?? "") : "",
    redo_ticket_id: preset?.redoTicketId ?? pair?.other_ticket_id ?? "",
  };
}

export function useScaleRemovalReasonForm(removal: ScaleRemoval | null, ticket?: Ticket | null): ScaleRemovalReasonForm {
  return useForm<ScaleRemovalReasonFormInput, unknown, ScaleRemovalReasonFormValues>({
    resolver: zodResolver(scaleRemovalReasonSchema),
    mode: "onSubmit",
    defaultValues: reasonDefaults(removal, ticket),
  });
}

const REDO_ERRORS = new Set(["scale_redo_in_use", "scale_redo_ticket_excluded"]);

export function applyReasonError(form: ScaleRemovalReasonForm, error: unknown): boolean {
  if (!isApiError(error)) return false;
  if (error.code === "scale_removal_reason_required") {
    form.setError("reason", { type: error.code, message: SCALE_REMOVAL_REASON_MESSAGES.required }, { shouldFocus: true });
    return true;
  }
  if (REDO_ERRORS.has(error.code) || (error.code === "invalid" && error.field === "redo_ticket_id")) {
    form.setError("redo_ticket_id", { type: error.code, message: error.message }, { shouldFocus: true });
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
  ticket,
}: {
  form: ScaleRemovalReasonForm;
  label: string;
  current: ScaleRemoval["reason"] | null;
  author?: string | null;
  ticket?: Ticket;
}) {
  const id = useId();
  const reasonId = `${id}-reason`;
  const noteId = `${id}-note`;
  const reason = useWatch({ control: form.control, name: "reason" });
  const note = useWatch({ control: form.control, name: "note" }) ?? "";
  const reasonError = form.formState.errors.reason?.message;
  const noteError = form.formState.errors.note?.message;
  const redoError = form.formState.errors.redo_ticket_id?.message;
  const redoId = `${id}-redo`;
  const other = reason === "other";
  const redone = reason === "wrong_weight_redone" && ticket !== undefined;
  const chosen = useWatch({ control: form.control, name: "redo_ticket_id" });
  const suggested =
    ticket !== undefined &&
    redosOf(ticket).some((redo) => redo.role === "old" && redo.status === "suggested" && redo.other_ticket_id === chosen);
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
        {other ? "Campo Explique o motivo, obrigatório" : redone ? "Campo Novo ticket, opcional" : ""}
      </p>
      {redone && ticket ? (
        <Field data-invalid={redoError ? true : undefined}>
          <FieldLabel htmlFor={redoId}>Novo ticket (opcional)</FieldLabel>
          <Controller
            control={form.control}
            name="redo_ticket_id"
            render={({ field }) => (
              <TicketCombobox
                id={redoId}
                ref={field.ref}
                ticket={ticket}
                value={field.value ? field.value : null}
                onChange={(next) => {
                  field.onChange(next ?? "");
                  form.clearErrors("redo_ticket_id");
                }}
                onBlur={field.onBlur}
                aria-invalid={redoError ? true : undefined}
                aria-describedby={redoError ? `${redoId}-error` : `${redoId}-help`}
              />
            )}
          />
          {redoError ? (
            <FieldErrorMessage id={`${redoId}-error`} message={redoError} />
          ) : (
            <FieldDescription id={`${redoId}-help`}>
              {suggested ? "Sugerido pelo sistema. Os dois tickets ficam ligados." : "Os dois tickets ficam ligados."}
            </FieldDescription>
          )}
        </Field>
      ) : null}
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
