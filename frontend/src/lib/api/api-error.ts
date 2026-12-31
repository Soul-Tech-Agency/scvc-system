import type { components } from "./schema";

type ErrorDetail = components["schemas"]["ErrorDetail"] & { reason?: string | null };

export const NETWORK_ERROR_CODE = "network";
export const COMPANY_REQUIRED_CODE = "company_required";
export const TOO_MANY_REQUESTS_CODE = "too_many_requests";
export const TOO_MANY_ATTEMPTS_CODE = "too_many_attempts";
export const TOO_MANY_ATTEMPTS_MESSAGE = "Muitas tentativas. Tente de novo mais tarde.";
export const TOO_MANY_REQUESTS_MESSAGE = "Muitas tentativas. Aguarde um minuto.";
export const TOO_MANY_REQUESTS_LATER_MESSAGE = "Muitas tentativas. Tente novamente mais tarde.";
export const TIMEOUT_CODE = "timeout";
export const BUSY_CODE = "busy";
export const TIMEOUT_MESSAGE = "A requisição demorou demais. Tente novamente em instantes.";
export const NETWORK_ERROR_MESSAGE =
  "Sem conexão com o servidor. Confira a internet e tente de novo.";
export const INTERNAL_ERROR_MESSAGE = "Erro interno. Tente novamente.";
export const SESSION_ENDED_MESSAGE =
  "Sua sessão terminou. Entre de novo para continuar.";

const MESSAGE_BY_STATUS: Record<number, string> = {
  401: SESSION_ENDED_MESSAGE,
  403: "Você não tem permissão para esta ação.",
  404: "Registro não encontrado.",
  429: TOO_MANY_REQUESTS_MESSAGE,
  503: TIMEOUT_MESSAGE,
};

const CODE_BY_STATUS: Record<number, string> = {
  400: "bad_request",
  401: "unauthenticated",
  403: "forbidden",
  404: "not_found",
  409: "conflict",
  429: TOO_MANY_REQUESTS_CODE,
  502: "gateway_error",
  503: TIMEOUT_CODE,
};

type ApiErrorInit = {
  status: number;
  code: string;
  message: string;
  field?: string | null;
  reason?: string | null;
  details?: Record<string, unknown>;
};

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly field: string | null;
  readonly reason: string | null;
  readonly details: Record<string, unknown>;

  constructor({ status, code, message, field = null, reason = null, details = {} }: ApiErrorInit) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
    this.field = field;
    this.reason = reason;
    this.details = details;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function readErrorDetail(body: unknown): ErrorDetail | null {
  if (!isRecord(body) || !isRecord(body.error)) return null;
  const { code, message, field, reason } = body.error;
  if (typeof code !== "string" || typeof message !== "string") return null;
  return {
    code,
    message,
    field: typeof field === "string" ? field : null,
    reason: typeof reason === "string" ? reason : null,
  };
}

function extrasOf(body: unknown): Record<string, unknown> {
  if (!isRecord(body) || !isRecord(body.error)) return {};
  const extras: Record<string, unknown> = { ...body, ...body.error };
  for (const key of ["error", "code", "message", "field"]) delete extras[key];
  return extras;
}

export async function apiErrorFromResponse(
  response: Response,
): Promise<ApiError> {
  const body: unknown = await response
    .clone()
    .json()
    .catch(() => null);
  const detail = readErrorDetail(body);
  if (detail) {
    return new ApiError({ status: response.status, ...detail, details: extrasOf(body) });
  }
  return new ApiError({
    status: response.status,
    code: CODE_BY_STATUS[response.status] ?? "internal",
    message: MESSAGE_BY_STATUS[response.status] ?? INTERNAL_ERROR_MESSAGE,
  });
}

export function sessionEndedError(): ApiError {
  return new ApiError({
    status: 401,
    code: "unauthenticated",
    message: SESSION_ENDED_MESSAGE,
  });
}

export function networkError(message: string = NETWORK_ERROR_MESSAGE): ApiError {
  return new ApiError({
    status: 0,
    code: NETWORK_ERROR_CODE,
    message,
  });
}

export function isApiError(error: unknown): error is ApiError {
  return error instanceof ApiError;
}

export function isCompanyRequired(error: unknown): boolean {
  return isApiError(error) && error.status === 400 && error.code === COMPANY_REQUIRED_CODE;
}

export function isTooManyAttempts(error: unknown): boolean {
  return (
    isApiError(error) &&
    (error.code === TOO_MANY_ATTEMPTS_CODE || error.code === TOO_MANY_REQUESTS_CODE)
  );
}

export function isNetworkError(error: unknown): boolean {
  return isApiError(error) && error.code === NETWORK_ERROR_CODE;
}

export function isTimeoutOrBusy(error: unknown): boolean {
  return (
    isApiError(error) &&
    error.status === 503 &&
    (error.code === TIMEOUT_CODE || error.code === BUSY_CODE)
  );
}

export function isExplainedRefusal(error: unknown): boolean {
  return isApiError(error) && error.code === "forbidden" && error.message !== MESSAGE_BY_STATUS[403];
}

export function isHandledByTheShell(error: unknown): boolean {
  return isApiError(error) && (error.status === 401 || isCompanyRequired(error));
}

export function errorMessage(error: unknown): string {
  return isApiError(error) ? error.message : INTERNAL_ERROR_MESSAGE;
}
