import { useQuery } from "@tanstack/react-query";
import { useCallback, useEffect, useRef, useSyncExternalStore } from "react";

import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import {
  ALL_HARVESTS_PARAM,
  DEFAULT_HARVEST_LIST_PARAMS,
  getDefaultHarvestId,
  setDefaultHarvestId,
  subscribeDefaultHarvest,
} from "@/lib/default-harvest";
import { useResetPage } from "@/lib/list-params";
import { harvestListQueryOptions, type Harvest } from "@/lib/records/harvests";

export type DefaultHarvest = {
  id: string | null;
  harvest: Harvest | null;
  ready: boolean;
  canChoose: boolean;
  harvests: readonly Harvest[];
  listStatus: "pending" | "error" | "success";
  retry: () => void;
  choose: (harvestId: string | null) => void;
  pick: (harvests: readonly Harvest[]) => Harvest | undefined;
};

export function useDefaultHarvest(): DefaultHarvest {
  const active = useActiveCompany();
  const canRead = useCan("harvest:read");
  const userId = active?.userId ?? null;
  const companyId = active?.company.id ?? null;
  const canChoose = canRead && userId !== null && companyId !== null;
  const read = useCallback(
    () => (canChoose && userId && companyId ? getDefaultHarvestId({ userId, companyId }) : null),
    [canChoose, userId, companyId],
  );
  const stored = useSyncExternalStore(subscribeDefaultHarvest, read, () => null);
  const list = useQuery({ ...harvestListQueryOptions(DEFAULT_HARVEST_LIST_PARAMS), enabled: canChoose });
  const harvests = list.data?.data ?? [];
  const found = stored === null ? null : (harvests.find((each) => each.id === stored) ?? null);
  const id = stored === null || (list.isSuccess && found === null) ? null : stored;

  const choose = useCallback(
    (harvestId: string | null) => {
      if (userId && companyId) setDefaultHarvestId({ userId, companyId }, harvestId);
    },
    [userId, companyId],
  );
  const pick = useCallback(
    (options: readonly Harvest[]) => (id === null ? undefined : options.find((each) => each.id === id)),
    [id],
  );

  return {
    id,
    harvest: found,
    ready: stored === null || !list.isPending,
    canChoose,
    harvests,
    listStatus: list.status,
    retry: () => void list.refetch(),
    choose,
    pick,
  };
}

export type HarvestFilter = {
  harvestId: string | null;
  defaultId: string | null;
  ready: boolean;
  shown: (param: string | null) => string | null;
  toParam: (next: string | null) => string | null;
  activeKeys: <K extends string>(keys: readonly K[]) => K[];
  clearedParam: string | null;
};

export function clearWithHarvest(
  harvest: Pick<HarvestFilter, "toParam">,
  clear: () => void,
  setFilters: (patch: { safra: string | null }) => unknown,
): void {
  clear();
  const next = harvest.toParam(null);
  if (next !== null) void setFilters({ safra: next });
}

export function useHarvestFilter(
  param: string | null,
  { skip = false, fallback = null }: { skip?: boolean; fallback?: string | null } = {},
): HarvestFilter {
  const platform = useDefaultHarvest();
  const resetPage = useResetPage();
  const defaultId = skip ? null : (platform.id ?? fallback);
  const shown = useCallback(
    (value: string | null) => (value === ALL_HARVESTS_PARAM ? null : (value ?? defaultId)),
    [defaultId],
  );
  const toParam = useCallback(
    (next: string | null) => {
      if (next === null) return defaultId === null ? null : ALL_HARVESTS_PARAM;
      return next === defaultId ? null : next;
    },
    [defaultId],
  );
  const previous = useRef<{ id: string | null } | null>(null);
  const followsDefault = param === null;

  useEffect(() => {
    if (!platform.ready) return;
    const before = previous.current;
    previous.current = { id: platform.id };
    if (before && before.id !== platform.id && followsDefault && !skip) resetPage();
  }, [platform.ready, platform.id, followsDefault, skip, resetPage]);

  const harvestId = shown(param);
  const activeKeys = useCallback(
    <K extends string>(keys: readonly K[]): K[] => {
      const rest = keys.filter((key) => key !== "safra");
      return harvestId === null ? rest : [...rest, "safra" as K];
    },
    [harvestId],
  );

  return {
    harvestId,
    defaultId,
    ready: skip || platform.ready,
    shown,
    toParam,
    activeKeys,
    clearedParam: toParam(null),
  };
}
