export const ACTIVE_COMPANY_KEY = "active_company_id";

function storage(): Storage | null {
  if (typeof window === "undefined") return null;
  try {
    return window.localStorage;
  } catch {
    return null;
  }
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
  }
}

export function clearActiveCompanyId(): void {
  try {
    storage()?.removeItem(ACTIVE_COMPANY_KEY);
  } catch {
    return;
  }
}
