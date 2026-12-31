import { useState, useSyncExternalStore } from "react";

import { forgetRegisterKeys } from "@/lib/api/register-key";
import { clearAllDrafts, clearCompanyDrafts } from "@/lib/drafts";
import { forgetNoticeSounds } from "@/lib/notice-sound";

export const ACTIVE_COMPANY_KEY = "active_company_id";
export const SESSION_USER_KEY = "active_user_id";

const NO_COMPANY = "";

type StorageKind = "localStorage" | "sessionStorage";

const listeners = new Set<() => void>();
const sessionListeners = new Set<() => void>();

let tabCompany: string | null = null;
let tabUser: string | null = null;
let timesLeft = 0;

function read(kind: StorageKind, key: string): string | null {
  if (typeof window === "undefined") return null;
  try {
    return window[kind].getItem(key);
  } catch {
    return null;
  }
}

function write(kind: StorageKind, key: string, value: string | null): void {
  if (typeof window === "undefined") return;
  try {
    if (value === null) window[kind].removeItem(key);
    else window[kind].setItem(key, value);
  } catch {
    return;
  }
}

function emit(): void {
  for (const listener of listeners) listener();
}

function hold(company: string): void {
  tabCompany = company;
  write("sessionStorage", ACTIVE_COMPANY_KEY, company);
}

export function getActiveCompanyId(): string | null {
  if (typeof window === "undefined") return null;
  if (tabCompany === null) {
    const stored = read("sessionStorage", ACTIVE_COMPANY_KEY) ?? read("localStorage", ACTIVE_COMPANY_KEY);
    if (stored !== null) hold(stored);
  }
  return tabCompany || null;
}

function leaveCompany(next: string): void {
  const previous = getActiveCompanyId();
  if (!previous || previous === next) return;
  clearCompanyDrafts(previous);
  forgetNoticeSounds();
}

export function setActiveCompanyId(companyId: string): void {
  leaveCompany(companyId);
  hold(companyId);
  write("localStorage", ACTIVE_COMPANY_KEY, companyId);
  emit();
}

export function clearActiveCompanyId(): void {
  leaveCompany(NO_COMPANY);
  hold(NO_COMPANY);
  emit();
}

function getTabUser(): string | null {
  return tabUser ?? read("sessionStorage", SESSION_USER_KEY);
}

export function timesSessionWasLeft(): number {
  return timesLeft;
}

function forgetTab(): void {
  timesLeft += 1;
  tabCompany = null;
  tabUser = null;
  write("sessionStorage", ACTIVE_COMPANY_KEY, null);
  write("sessionStorage", SESSION_USER_KEY, null);
  clearAllDrafts();
  forgetRegisterKeys();
  forgetNoticeSounds();
}

export function endSharedSession(): void {
  forgetTab();
  write("localStorage", ACTIVE_COMPANY_KEY, null);
  write("localStorage", SESSION_USER_KEY, null);
  emit();
}

function leaveSession(): void {
  if (getTabUser() === null && getActiveCompanyId() === null) return;
  forgetTab();
  emit();
  for (const listener of sessionListeners) listener();
}

export function shareSessionUser(userId: string): void {
  if (isAnotherUser(userId)) leaveSession();
  tabUser = userId;
  write("sessionStorage", SESSION_USER_KEY, userId);
  write("localStorage", SESSION_USER_KEY, userId);
}

function isAnotherUser(userId: string | null): boolean {
  const user = getTabUser();
  return user !== null && userId !== null && userId !== user;
}

function onStorage(event: StorageEvent): void {
  if (event.key === null) {
    leaveSession();
    return;
  }
  if (event.key !== ACTIVE_COMPANY_KEY && event.key !== SESSION_USER_KEY) return;
  if (event.newValue === null || (event.key === SESSION_USER_KEY && isAnotherUser(event.newValue))) {
    leaveSession();
    return;
  }
  const hadCompany = (tabCompany ?? read("sessionStorage", ACTIVE_COMPANY_KEY)) !== null;
  if (event.key === ACTIVE_COMPANY_KEY && !hadCompany) {
    hold(event.newValue);
    emit();
  }
}

function onFocus(): void {
  if (document.visibilityState === "hidden") return;
  const sharedUser = read("localStorage", SESSION_USER_KEY);
  if (isAnotherUser(sharedUser)) {
    leaveSession();
    return;
  }
  if (sharedUser === null || sharedUser !== getTabUser()) return;
  const companyId = getActiveCompanyId();
  if (companyId) write("localStorage", ACTIVE_COMPANY_KEY, companyId);
}

if (typeof window !== "undefined") {
  window.addEventListener("storage", onStorage);
  window.addEventListener("focus", onFocus);
  document.addEventListener("visibilitychange", onFocus);
}

export function subscribeActiveCompany(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function subscribeSessionLeft(listener: () => void): () => void {
  sessionListeners.add(listener);
  return () => {
    sessionListeners.delete(listener);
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
