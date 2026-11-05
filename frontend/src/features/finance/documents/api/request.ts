import { getActiveCompanyId } from "@/lib/active-company";
import {
  ApiError,
  INTERNAL_ERROR_MESSAGE,
  apiErrorFromResponse,
  networkError,
  sessionEndedError,
} from "@/lib/api/api-error";
import { COMPANY_HEADER, apiUrl } from "@/lib/api/client";
import { blocksRequestsFrom, isSessionGateClosed, openSessionGate } from "@/lib/session-gate";

/** An API error that keeps what the body carried besides code, message and field (for example `duplicates`). */
export class DocumentApiError extends ApiError {
  readonly details: Record<string, unknown>;

  constructor(base: ApiError, details: Record<string, unknown>) {
    super({ status: base.status, code: base.code, message: base.message, field: base.field });
    this.name = "DocumentApiError";
    this.details = details;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export async function documentErrorFrom(response: Response): Promise<ApiError> {
  const base = await apiErrorFromResponse(response);
  const body: unknown = await response.clone().json().catch(() => null);
  const inner = isRecord(body) && isRecord(body.error) ? body.error : {};
  const outer = isRecord(body) ? body : {};
  return new DocumentApiError(base, { ...outer, ...inner });
}

export function detailsOf(error: unknown): Record<string, unknown> {
  return error instanceof DocumentApiError ? error.details : {};
}

export function guardSession(): void {
  if (!isSessionGateClosed()) return;
  const pathname = typeof window === "undefined" ? "/" : window.location.pathname;
  if (blocksRequestsFrom(pathname)) throw sessionEndedError();
  openSessionGate();
}

export type RequestOptions = {
  query?: Record<string, string | number | boolean | undefined | null>;
  json?: unknown;
  form?: FormData;
  headers?: Record<string, string>;
  signal?: AbortSignal;
};

function urlWith(path: string, query: RequestOptions["query"]): string {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query ?? {})) {
    if (value !== undefined && value !== null && value !== "") params.set(key, String(value));
  }
  const text = params.toString();
  return apiUrl(text === "" ? path : `${path}?${text}`);
}

export async function rawRequest(method: string, path: string, options: RequestOptions = {}): Promise<Response> {
  guardSession();
  const headers = new Headers(options.headers);
  const company = getActiveCompanyId();
  if (company && !headers.has(COMPANY_HEADER)) headers.set(COMPANY_HEADER, company);
  let body: BodyInit | undefined;
  if (options.form) body = options.form;
  else if (options.json !== undefined) {
    headers.set("Content-Type", "application/json");
    body = JSON.stringify(options.json);
  }
  let response: Response;
  try {
    response = await fetch(urlWith(path, options.query), {
      method,
      headers,
      body,
      credentials: "include",
      signal: options.signal,
    });
  } catch (error) {
    if (error instanceof DOMException && error.name === "AbortError") throw error;
    throw networkError();
  }
  if (!response.ok) throw await documentErrorFrom(response);
  return response;
}

export async function requestJson<T>(method: string, path: string, options: RequestOptions = {}): Promise<T> {
  const response = await rawRequest(method, path, { ...options, headers: { Accept: "application/json", ...options.headers } });
  const text = await response.text();
  if (text === "") throw new ApiError({ status: 500, code: "internal", message: INTERNAL_ERROR_MESSAGE });
  try {
    return JSON.parse(text) as T;
  } catch {
    throw new ApiError({ status: 500, code: "internal", message: INTERNAL_ERROR_MESSAGE });
  }
}
