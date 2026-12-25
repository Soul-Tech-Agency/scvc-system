import { useActiveCompany } from "@/lib/account/active-company-context";

import { ApiError, isApiError } from "./api-error";

export const LOST_ANSWER_CODE = "lost_answer";
export const ALREADY_SAVED_CODE = "already_saved";
export const RENEWED_CODE = "lost_answer_of_renewed_key";
export const LOST_ANSWER_MESSAGE =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
export const ALREADY_SAVED_MESSAGE = "Este registro já tinha sido salvo. Nada foi duplicado.";
export const REGISTER_AS_NEW_LABEL = "Registrar como novo";

export const REGISTER_KEY_ERRORS = {
  [LOST_ANSWER_CODE]: "alert",
  [RENEWED_CODE]: "none",
  [ALREADY_SAVED_CODE]: "alert",
  idempotency_key_reused: "alert",
  idempotency_record_removed: "alert",
} as const;

const STORAGE_PREFIX = "chave_envio:";
const keysInMemory = new Map<string, string>();
const keysInUse = new Map<string, { sending: number; unresolved: number; renewed: boolean }>();

export function isEarlierRecordError(code: unknown): boolean {
  return (
    code === ALREADY_SAVED_CODE || code === "idempotency_key_reused" || code === "idempotency_record_removed"
  );
}

export function mayHaveBeenSaved(error: unknown): boolean {
  return isLostAnswer(error) || (isApiError(error) && isEarlierRecordError(error.code));
}

export function isFirstAnswerLost(error: unknown): boolean {
  return isApiError(error) && error.code === LOST_ANSWER_CODE && error.details.keyWasNew === true;
}

export function refuseUnexpectedRepeat<T extends { alreadySaved: boolean }>(saved: T, answerLost = false): T {
  if (!saved.alreadySaved || answerLost) return saved;
  throw new ApiError({ status: 422, code: ALREADY_SAVED_CODE, message: ALREADY_SAVED_MESSAGE });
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

export function forgetRegisterKeys(): void {
  for (const use of keysInUse.values()) use.renewed = true;
  keysInMemory.clear();
  try {
    for (const name of Object.keys(window.sessionStorage)) {
      if (name.startsWith(STORAGE_PREFIX)) window.sessionStorage.removeItem(name);
    }
  } catch {
    return;
  }
}

export function isLostAnswer(error: unknown): boolean {
  return !isApiError(error) || error.status === 0 || error.status === 408 || error.status >= 500;
}

async function sendWithKey<T>(name: string, request: (key: string) => Promise<T>): Promise<T> {
  const pending = keptKey(name);
  const key = pending ?? crypto.randomUUID();
  if (!pending) keepKey(name, key);
  const use = keysInUse.get(key) ?? { sending: 0, unresolved: 0, renewed: false };
  keysInUse.set(key, use);
  use.sending += 1;
  const unresolvedBefore = use.unresolved;
  const settle = () => {
    const alone = use.sending === 0 && use.unresolved === unresolvedBefore;
    if (alone && keptKey(name) === key) forgetKey(name);
  };
  try {
    const result = await request(key).finally(() => {
      use.sending -= 1;
      if (use.sending === 0) keysInUse.delete(key);
    });
    settle();
    return result;
  } catch (error) {
    const lost = isLostAnswer(error);
    const alreadySaved = isApiError(error) && error.code === ALREADY_SAVED_CODE;
    if (lost || pending || alreadySaved) use.unresolved += 1;
    else settle();
    if (!lost) throw error;
    throw new ApiError({
      status: isApiError(error) ? error.status : 0,
      code: use.renewed ? RENEWED_CODE : LOST_ANSWER_CODE,
      message: LOST_ANSWER_MESSAGE,
      details: { keyWasNew: !pending },
    });
  }
}

function renewKey(name: string): void {
  const use = keysInUse.get(keptKey(name) ?? "");
  if (use) use.renewed = true;
  forgetKey(name);
}

export function useRegisterKeys(path: string) {
  const active = useActiveCompany();
  const activeId = active?.company.id;
  const member = active?.userId ?? active?.membership.member_id ?? "";
  return (form?: string, companyId = activeId) => {
    const name = `${STORAGE_PREFIX}${companyId ?? ""}:${member}:${path}${form ? `:${form}` : ""}`;
    return {
      companyId,
      send: <T>(request: (key: string) => Promise<T>) => sendWithKey(name, request),
      renew: () => renewKey(name),
    };
  };
}

export function useRegisterKey(path: string, form?: string) {
  return useRegisterKeys(path)(form);
}
