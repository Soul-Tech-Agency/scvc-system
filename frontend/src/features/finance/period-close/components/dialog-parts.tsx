"use client";

import { CircleAlert } from "lucide-react";
import type { ReactNode } from "react";
import type { Control } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Input } from "@/components/ui/input";
import { ApiError, isApiError } from "@/lib/api/api-error";

import type { ReasonInput, ReasonValues } from "../schemas/period-close-schemas";
import { DIALOG_TEXTS } from "../lib/texts";

export const CONFLICT_CODE = "conflict";

export function isConflict(error: unknown): boolean {
  return isApiError(error) && error.status === 409 && error.code === CONFLICT_CODE;
}

export function dialogMessage(error: unknown): string {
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
