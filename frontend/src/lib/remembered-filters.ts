import { createContext, useContext } from "react";

import { cleanValues, type RememberedParams, type RememberedValues } from "@/lib/remembered-screens";

export const REMEMBERED_FILTERS_PREFIX = "filtros:";

export type RememberedScope = { userId: string; companyId: string; screen: string };

export type RememberedFilters = {
  restored: boolean;
  forget: () => void;
};

export const RememberedFiltersContext = createContext<RememberedFilters>({
  restored: false,
  forget: () => undefined,
});

export function useRememberedFilters(): RememberedFilters {
  return useContext(RememberedFiltersContext);
}

function storage(): Storage | null {
  if (typeof window === "undefined") return null;
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

export function rememberedFiltersKey({ userId, companyId, screen }: RememberedScope): string {
  return `${REMEMBERED_FILTERS_PREFIX}${userId}:${companyId}:${screen}`;
}

export function readRememberedFilters(scope: RememberedScope, params: RememberedParams): RememberedValues {
  try {
    const raw = storage()?.getItem(rememberedFiltersKey(scope)) ?? null;
    return raw === null ? {} : cleanValues(params, JSON.parse(raw));
  } catch {
    return {};
  }
}

export function writeRememberedFilters(scope: RememberedScope, values: RememberedValues): void {
  try {
    const store = storage();
    if (Object.keys(values).length === 0) store?.removeItem(rememberedFiltersKey(scope));
    else store?.setItem(rememberedFiltersKey(scope), JSON.stringify(values));
  } catch {
    return;
  }
}

export function clearRememberedFilters(): void {
  try {
    const store = storage();
    if (!store) return;
    const keys = Array.from({ length: store.length }, (_, index) => store.key(index));
    for (const key of keys) {
      if (key?.startsWith(REMEMBERED_FILTERS_PREFIX)) store.removeItem(key);
    }
  } catch {
    return;
  }
}
