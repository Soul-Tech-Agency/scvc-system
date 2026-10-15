import type { FieldValues, Path, UseFormReturn } from "react-hook-form";

import {
  errorMessage,
  isApiError,
  isHandledByTheShell,
} from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

export const FORM_ALERT_ERROR = "root.api";

export type ApiErrorTarget<TFieldValues extends FieldValues> =
  | Path<TFieldValues>
  | "alert"
  | "toast"
  | "none";

export type ApiErrorOptions<TFieldValues extends FieldValues> = {
  fields?: Partial<Record<string, Path<TFieldValues>>>;
  codes?: Partial<Record<string, ApiErrorTarget<TFieldValues>>>;
  fallback?: ApiErrorTarget<TFieldValues>;
};

type FormErrorApi<TFieldValues extends FieldValues> = Pick<
  UseFormReturn<TFieldValues>,
  "setError" | "getValues"
>;

const INVALID_STATUS = 422;
const INVALID_CODE = "invalid";

function hasPath(values: unknown, path: string): boolean {
  let current: unknown = values;
  for (const key of path.split(".")) {
    if (typeof current !== "object" || current === null || !(key in current)) {
      return false;
    }
    current = (current as Record<string, unknown>)[key];
  }
  return true;
}

function fieldOf<TFieldValues extends FieldValues>(
  form: FormErrorApi<TFieldValues>,
  field: string | null,
  options: ApiErrorOptions<TFieldValues>,
): Path<TFieldValues> | null {
  if (!field) return null;
  const mapped = options.fields?.[field];
  if (mapped) return mapped;
  return hasPath(form.getValues(), field) ? (field as Path<TFieldValues>) : null;
}

export function apiErrorTarget<TFieldValues extends FieldValues>(
  form: FormErrorApi<TFieldValues>,
  error: unknown,
  options: ApiErrorOptions<TFieldValues> = {},
): ApiErrorTarget<TFieldValues> {
  if (!isApiError(error)) return options.fallback ?? "toast";
  if (isHandledByTheShell(error)) return "none";
  const byCode = options.codes?.[error.code];
  if (byCode) return byCode;
  if (error.status === INVALID_STATUS && error.code === INVALID_CODE) {
    return fieldOf(form, error.field, options) ?? "alert";
  }
  return options.fallback ?? "toast";
}

export function applyApiError<TFieldValues extends FieldValues>(
  form: FormErrorApi<TFieldValues>,
  error: unknown,
  options: ApiErrorOptions<TFieldValues> = {},
): ApiErrorTarget<TFieldValues> {
  const target = apiErrorTarget(form, error, options);
  const message = errorMessage(error);
  const type = isApiError(error) ? error.code : "internal";
  if (target === "toast") {
    notify.error(message);
  } else if (target === "alert") {
    form.setError(FORM_ALERT_ERROR, { type, message });
  } else if (target !== "none") {
    form.setError(target, { type, message }, { shouldFocus: true });
  }
  return target;
}
