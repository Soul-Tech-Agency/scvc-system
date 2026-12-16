"use client";

import { CircleAlert } from "lucide-react";
import type { ReactNode } from "react";
import { useWatch, type Control } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Input } from "@/components/ui/input";
import { ApiError, isApiError, isNetworkError } from "@/lib/api/api-error";

import { usePoliteText } from "@/features/finance/lib/use-polite-text";

import { REASON_MAX, reasonLength, type ReasonInput, type ReasonValues } from "../schemas/period-close-schemas";
import { DIALOG_TEXTS } from "../lib/texts";

export const CONFLICT_CODE = "conflict";

export function isConflict(error: unknown): boolean {
  return isApiError(error) && error.status === 409 && error.code === CONFLICT_CODE;
}

export function dialogMessage(error: unknown): string {
  if (isNetworkError(error)) return DIALOG_TEXTS.network;
  if (isConflict(error)) return DIALOG_TEXTS.conflict;
  if (isApiError(error)) return error.message;
  return DIALOG_TEXTS.network;
}

export function withDialogMessage(error: unknown): unknown {
  if (!isApiError(error)) return error;
  const message = dialogMessage(error);
  if (message === error.message) return error;
  return new ApiError({
    status: error.status,
    code: error.code,
    message,
    field: error.field,
    reason: error.reason,
    details: error.details,
  });
}

export function DialogAlert({ message, children }: { message: string; children?: ReactNode }) {
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>{message}</p>
        {children}
      </AlertDescription>
    </Alert>
  );
}

function Counter({ control }: { control: Control<ReasonInput, unknown, ReasonValues> }) {
  const reason = useWatch({ control, name: "reason" });
  const text = `${reasonLength(reason)}/${REASON_MAX}`;
  const polite = usePoliteText(text);
  return (
    <>
      <span aria-hidden="true" className="tabular-nums">
        {text}
      </span>
      <span className="sr-only" aria-live="polite">
        {polite}
      </span>
    </>
  );
}

export function ReasonField({
  control,
  disabled,
}: {
  control: Control<ReasonInput, unknown, ReasonValues>;
  disabled?: boolean;
}) {
  return (
    <FormField
      control={control}
      name="reason"
      label={DIALOG_TEXTS.reason}
      note={<Counter control={control} />}
      render={({ field, controlProps }) => (
        <Input
          {...controlProps}
          {...field}
          disabled={disabled}
          autoComplete="off"
          className="max-md:h-11"
        />
      )}
    />
  );
}
