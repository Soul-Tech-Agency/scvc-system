import { useActiveCompany } from "@/lib/account/active-company-context";

import { ApiError, isApiError } from "./api-error";

export const LOST_ANSWER_CODE = "lost_answer";
export const LOST_ANSWER_MESSAGE =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
export const ALREADY_SAVED_MESSAGE = "Este registro já tinha sido salvo. Nada foi duplicado.";
export const REGISTER_AS_NEW_LABEL = "Registrar como novo";

export const REGISTER_KEY_ERRORS = {
  [LOST_ANSWER_CODE]: "alert",
  idempotency_key_reused: "alert",
  idempotency_record_removed: "alert",
} as const;

const STORAGE_PREFIX = "chave_envio:";
const keysInMemory = new Map<string, string>();

export function isEarlierRecordError(code: unknown): boolean {
  return code === "idempotency_key_reused" || code === "idempotency_record_removed";
}

function keptKey(name: string): string | null {
  try {
    return window.sessionStorage.getItem(name) ?? keysInMemory.get(name) ?? null;
  } catch {
    return keysInMemory.get(name) ?? null;
  }
}

function keepKey(name: string, key: string): void {
  try {
    window.sessionStorage.setItem(name, key);
  } catch {
    keysInMemory.set(name, key);
  }
}

function forgetKey(name: string): void {
  keysInMemory.delete(name);
  try {
    window.sessionStorage.removeItem(name);
  } catch {
    return;
  }
}

function isLostAnswer(error: unknown): boolean {
  return !isApiError(error) || error.status === 0 || error.status === 408 || error.status >= 500;
}

async function sendWithKey<T>(name: string, request: (key: string) => Promise<T>): Promise<T> {
  const pending = keptKey(name);
  const key = pending ?? crypto.randomUUID();
  if (!pending) keepKey(name, key);
  const settle = () => {
    if (keptKey(name) === key) forgetKey(name);
  };
  try {
    const result = await request(key);
    settle();
    return result;
  } catch (error) {
    if (isLostAnswer(error)) {
      throw new ApiError({
        status: isApiError(error) ? error.status : 0,
        code: LOST_ANSWER_CODE,
        message: LOST_ANSWER_MESSAGE,
      });
    }
    if (!pending) settle();
    throw error;
  }
}

export function useRegisterKey(path: string, form?: string) {
  const active = useActiveCompany();
  const companyId = active?.company.id;
  const member = active?.userId ?? active?.membership.member_id ?? "";
  const name = `${STORAGE_PREFIX}${companyId ?? ""}:${member}:${path}${form ? `:${form}` : ""}`;
  return {
    companyId,
    send: <T>(request: (key: string) => Promise<T>) => sendWithKey(name, request),
    renew: () => forgetKey(name),
  };
}
