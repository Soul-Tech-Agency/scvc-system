import type { components } from "./schema";

type ErrorDetail = components["schemas"]["ErrorDetail"];

export const NETWORK_ERROR_CODE = "network";
export const COMPANY_REQUIRED_CODE = "company_required";
export const NETWORK_ERROR_MESSAGE =
  "Sem conexão com o servidor. Confira a internet e tente de novo.";
export const INTERNAL_ERROR_MESSAGE = "Erro interno. Tente novamente.";
export const SESSION_ENDED_MESSAGE =
  "Sua sessão terminou. Entre de novo para continuar.";

const MESSAGE_BY_STATUS: Record<number, string> = {
  401: SESSION_ENDED_MESSAGE,
  403: "Você não tem permissão para esta ação.",
  404: "Registro não encontrado.",
  429: "Muitas tentativas. Aguarde um minuto.",
};

const CODE_BY_STATUS: Record<number, string> = {
  400: "bad_request",
  401: "unauthenticated",
  403: "forbidden",
  404: "not_found",
  409: "conflict",
  429: "too_many_requests",
  502: "gateway_error",
};

type ApiErrorInit = {
  status: number;
  code: string;
  message: string;
  field?: string | null;
};

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly field: string | null;

  constructor({ status, code, message, field = null }: ApiErrorInit) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
    this.field = field;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function readErrorDetail(body: unknown): ErrorDetail | null {
  if (!isRecord(body) || !isRecord(body.error)) return null;
  const { code, message, field } = body.error;
  if (typeof code !== "string" || typeof message !== "string") return null;
  return { code, message, field: typeof field === "string" ? field : null };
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
    return new ApiError({ status: response.status, ...detail });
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

export function networkError(): ApiError {
  return new ApiError({
    status: 0,
    code: NETWORK_ERROR_CODE,
    message: NETWORK_ERROR_MESSAGE,
  });
}

export function isApiError(error: unknown): error is ApiError {
  return error instanceof ApiError;
}

export function isCompanyRequired(error: unknown): boolean {
  return isApiError(error) && error.status === 400 && error.code === COMPANY_REQUIRED_CODE;
}

export function isHandledByTheShell(error: unknown): boolean {
  return isApiError(error) && (error.status === 401 || isCompanyRequired(error));
}

export function errorMessage(error: unknown): string {
  return isApiError(error) ? error.message : INTERNAL_ERROR_MESSAGE;
}
