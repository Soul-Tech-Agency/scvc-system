import { isApiError } from "@/lib/api/api-error";

export function isForbidden(error: unknown): boolean {
  return isApiError(error) && error.status === 403;
}

export function isNotFound(error: unknown): boolean {
  return isApiError(error) && error.status === 404;
}

export function hasCode(error: unknown, code: string): boolean {
  return isApiError(error) && error.code === code;
}

export function isGeneralConflict(error: unknown): boolean {
  return hasCode(error, "conflict");
}
