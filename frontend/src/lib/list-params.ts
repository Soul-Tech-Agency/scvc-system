import {
  createParser,
  parseAsNumberLiteral,
  useQueryStates,
  type Nullable,
  type UseQueryStatesKeysMap,
  type Values,
} from "nuqs";
import { useCallback, useMemo } from "react";

import { cleanSearch } from "@/lib/normalize-search";
import { useRememberedFilters } from "@/lib/remembered-filters";

export const PAGE_SIZES = [20, 50, 100] as const;

export type PageSize = (typeof PAGE_SIZES)[number];

export const DEFAULT_PAGE_SIZE: PageSize = 20;

export const MAX_PAGE = 2_147_483_647;

export function isPageSize(value: number): value is PageSize {
  return (PAGE_SIZES as readonly number[]).includes(value);
}

export const parseAsPage = createParser({
  parse: (value: string) => {
    if (!/^\d+$/.test(value)) return null;
    const page = Number(value);
    return Number.isSafeInteger(page) && page >= 1 && page <= MAX_PAGE ? page : null;
  },
  serialize: (value: number) => String(value),
});

export const paginationParsers = {
  pagina: parseAsPage.withDefault(1),
  por_pagina: parseAsNumberLiteral(PAGE_SIZES).withDefault(DEFAULT_PAGE_SIZE),
};

const pageOnly = { pagina: paginationParsers.pagina };

export const searchParser = createParser({
  parse: (value: string) => cleanSearch(value) || null,
  serialize: (value: string) => value,
}).withDefault("");

export type PaginationParams = {
  page: number;
  perPage: PageSize;
  setPage: (page: number) => void;
  setPerPage: (perPage: number) => void;
  resetPage: () => void;
  apiParams: { page: number; per_page: PageSize };
};

export function usePaginationParams(): PaginationParams {
  const [{ pagina, por_pagina }, setParams] = useQueryStates(paginationParsers);
  const page = Math.max(1, pagina);

  const setPage = useCallback(
    (next: number) => {
      const valid = Number.isSafeInteger(next) && next > 1 && next <= MAX_PAGE;
      void setParams({ pagina: valid ? next : null });
    },
    [setParams],
  );
  const setPerPage = useCallback(
    (next: number) => {
      if (!isPageSize(next)) return;
      void setParams({ por_pagina: next, pagina: null });
    },
    [setParams],
  );
  const resetPage = useCallback(() => {
    void setParams({ pagina: null });
  }, [setParams]);

  return {
    page,
    perPage: por_pagina,
    setPage,
    setPerPage,
    resetPage,
    apiParams: { page, per_page: por_pagina },
  };
}

export function useResetPage(): () => void {
  const [, setParams] = useQueryStates(pageOnly);
  return useCallback(() => {
    void setParams({ pagina: null });
  }, [setParams]);
}

export type ListFilters<TParsers extends UseQueryStatesKeysMap> = {
  filters: Values<TParsers>;
  setFilters: (patch: Partial<Nullable<Values<TParsers>>>) => void;
  clearFilters: () => void;
  activeKeys: (keyof TParsers)[];
  isFiltered: boolean;
};

function isActive(value: unknown, defaultValue: unknown): boolean {
  if (value === null || value === undefined || value === "") return false;
  return value !== defaultValue;
}

export function useListFilters<TParsers extends UseQueryStatesKeysMap>(
  parsers: TParsers,
): ListFilters<TParsers> {
  const [filters, setValues] = useQueryStates(parsers);
  const resetPage = useResetPage();
  const { forget } = useRememberedFilters();

  const setFilters = useCallback(
    (patch: Partial<Nullable<Values<TParsers>>>) => {
      void setValues(patch);
      resetPage();
    },
    [setValues, resetPage],
  );

  const clearFilters = useCallback(() => {
    forget();
    void setValues(null);
    resetPage();
  }, [forget, setValues, resetPage]);

  const activeKeys = useMemo(
    () =>
      (Object.keys(parsers) as (keyof TParsers)[]).filter((key) =>
        isActive(filters[key], parsers[key].defaultValue),
      ),
    [parsers, filters],
  );

  return {
    filters,
    setFilters,
    clearFilters,
    activeKeys,
    isFiltered: activeKeys.length > 0,
  };
}
