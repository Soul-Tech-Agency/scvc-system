import { useSyncExternalStore } from "react";

export const ACTIVE_COMPANY_KEY = "active_company_id";

const listeners = new Set<() => void>();

function storage(): Storage | null {
  if (typeof window === "undefined") return null;
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

function emit(): void {
  for (const listener of listeners) listener();
}

export function getActiveCompanyId(): string | null {
  try {
    return storage()?.getItem(ACTIVE_COMPANY_KEY) ?? null;
  } catch {
    return null;
  }
}

export function setActiveCompanyId(companyId: string): void {
  try {
    storage()?.setItem(ACTIVE_COMPANY_KEY, companyId);
  } catch {
    return;
  } finally {
    emit();
  }
}

export function clearActiveCompanyId(): void {
  try {
    storage()?.removeItem(ACTIVE_COMPANY_KEY);
  } catch {
    return;
  } finally {
    emit();
  }
}

export function subscribeActiveCompany(listener: () => void): () => void {
  const onStorage = (event: StorageEvent) => {
    if (event.key === ACTIVE_COMPANY_KEY || event.key === null) listener();
  };
  listeners.add(listener);
  window.addEventListener("storage", onStorage);
  return () => {
    listeners.delete(listener);
    window.removeEventListener("storage", onStorage);
  };
}

export function useActiveCompanyId(): string | null {
  return useSyncExternalStore(subscribeActiveCompany, getActiveCompanyId, () => null);
}
