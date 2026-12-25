import { useState, useSyncExternalStore } from "react";

import { clearCompanyDrafts } from "@/lib/drafts";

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

function leaveCompany(next: string | null): void {
  const previous = getActiveCompanyId();
  if (previous && previous !== next) clearCompanyDrafts(previous);
}

export function setActiveCompanyId(companyId: string): void {
  try {
    leaveCompany(companyId);
    storage()?.setItem(ACTIVE_COMPANY_KEY, companyId);
  } catch {
    return;
  } finally {
    emit();
  }
}

export function clearActiveCompanyId(): void {
  try {
    leaveCompany(null);
    storage()?.removeItem(ACTIVE_COMPANY_KEY);
  } catch {
    return;
  } finally {
    emit();
  }
}

export function subscribeActiveCompany(listener: () => void): () => void {
  const onStorage = (event: StorageEvent) => {
    if (event.key === ACTIVE_COMPANY_KEY && event.oldValue && event.oldValue !== event.newValue) {
      clearCompanyDrafts(event.oldValue);
    }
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

export function useCompanyWhileOpen(open: boolean): string | null {
  const active = useActiveCompanyId();
  const [pinned, setPinned] = useState<string | null>(null);
  if (open && pinned === null && active !== null) setPinned(active);
  if (!open && pinned !== null) setPinned(null);
  return pinned ?? active;
}
