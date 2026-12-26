import { ACTIVE_COMPANY_KEY, SESSION_USER_KEY } from "@/lib/active-company";

function change(key: string, newValue: string | null): void {
  const oldValue = window.localStorage.getItem(key);
  if (newValue === null) window.localStorage.removeItem(key);
  else window.localStorage.setItem(key, newValue);
  if (oldValue === newValue) return;
  window.dispatchEvent(new StorageEvent("storage", { key, oldValue, newValue }));
}

export function otherTabChooses(companyId: string): void {
  change(ACTIVE_COMPANY_KEY, companyId);
}

export function otherTabSignsOut(): void {
  change(ACTIVE_COMPANY_KEY, null);
  change(SESSION_USER_KEY, null);
}

export function otherTabSignsInAs(userId: string): void {
  change(SESSION_USER_KEY, userId);
}
