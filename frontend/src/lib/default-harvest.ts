export const DEFAULT_HARVEST_PREFIX = "safra_padrao:";
export const ALL_HARVESTS_PARAM = "todas";
export const DEFAULT_HARVEST_LIST_PARAMS = { per_page: 100 };

export type DefaultHarvestScope = { userId: string; companyId: string };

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

export function defaultHarvestKey({ userId, companyId }: DefaultHarvestScope): string {
  return `${DEFAULT_HARVEST_PREFIX}${userId}:${companyId}`;
}

export function getDefaultHarvestId(scope: DefaultHarvestScope): string | null {
  try {
    const value = storage()?.getItem(defaultHarvestKey(scope)) ?? null;
    return value === "" ? null : value;
  } catch {
    return null;
  }
}

export function setDefaultHarvestId(scope: DefaultHarvestScope, harvestId: string | null): void {
  try {
    const store = storage();
    if (harvestId === null) store?.removeItem(defaultHarvestKey(scope));
    else store?.setItem(defaultHarvestKey(scope), harvestId);
  } catch {
    return;
  } finally {
    emit();
  }
}

export function subscribeDefaultHarvest(listener: () => void): () => void {
  const onStorage = (event: StorageEvent) => {
    if (event.key === null || event.key.startsWith(DEFAULT_HARVEST_PREFIX)) listener();
  };
  listeners.add(listener);
  window.addEventListener("storage", onStorage);
  return () => {
    listeners.delete(listener);
    window.removeEventListener("storage", onStorage);
  };
}
