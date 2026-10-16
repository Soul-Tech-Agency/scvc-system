import { act, renderHook, waitFor } from "@testing-library/react";
import { parseAsStringLiteral } from "nuqs";
import {
  NuqsTestingAdapter,
  type OnUrlUpdateFunction,
} from "nuqs/adapters/testing";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { searchParser, useListFilters, usePaginationParams } from "./list-params";

function wrapperWith(searchParams: string, onUrlUpdate?: OnUrlUpdateFunction) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate}>
        {children}
      </NuqsTestingAdapter>
    );
  };
}

describe("usePaginationParams", () => {
  it("starts on page 1 with 20 rows", () => {
    const { result } = renderHook(() => usePaginationParams(), { wrapper: wrapperWith("") });

    expect(result.current.page).toBe(1);
    expect(result.current.perPage).toBe(20);
    expect(result.current.apiParams).toEqual({ page: 1, per_page: 20 });
  });

  it("reads pagina and por_pagina, and ignores page sizes the screen does not offer", () => {
    const valid = renderHook(() => usePaginationParams(), {
      wrapper: wrapperWith("?pagina=3&por_pagina=50"),
    });
    const invalid = renderHook(() => usePaginationParams(), {
      wrapper: wrapperWith("?pagina=0&por_pagina=30"),
    });

    expect(valid.result.current.apiParams).toEqual({ page: 3, per_page: 50 });
    expect(invalid.result.current.apiParams).toEqual({ page: 1, per_page: 20 });
  });

  it("goes back to page 1 when the page size changes", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const { result } = renderHook(() => usePaginationParams(), {
      wrapper: wrapperWith("?pagina=3", onUrlUpdate),
    });

    await act(async () => {
      result.current.setPerPage(100);
    });

    await waitFor(() =>
      expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?por_pagina=100"),
    );
  });

  it("writes the page, and removes it on page 1", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const { result } = renderHook(() => usePaginationParams(), {
      wrapper: wrapperWith("", onUrlUpdate),
    });

    await act(async () => {
      result.current.setPage(4);
    });
    await waitFor(() =>
      expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?pagina=4"),
    );

    await act(async () => {
      result.current.resetPage();
    });
    await waitFor(() =>
      expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe(""),
    );
  });
});

describe("usePaginationParams, what the URL can hold", () => {
  const apiParamsFor = (search: string) =>
    renderHook(() => usePaginationParams(), { wrapper: wrapperWith(search) }).result.current.apiParams;

  it("falls back to page 1 and 20 rows for each kind of bad value", () => {
    for (const search of [
      "?pagina=0",
      "?pagina=-4",
      "?pagina=abc",
      "?pagina=",
      "?por_pagina=0",
      "?por_pagina=7",
      "?por_pagina=1000",
      "?por_pagina=abc",
      "?por_pagina=",
    ]) {
      expect(apiParamsFor(search), search).toEqual({ page: 1, per_page: 20 });
    }
  });

  it("never sends a page that is not a whole number", () => {
    for (const search of ["?pagina=2.7", "?pagina=1e2", "?pagina=3abc"]) {
      const { page } = apiParamsFor(search);
      expect(Number.isSafeInteger(page), `${search} gave ${page}`).toBe(true);
      expect(page, search).toBeGreaterThanOrEqual(1);
    }
  });

  it("never sends a page the API cannot take (int32)", () => {
    for (const search of ["?pagina=3000000000", "?pagina=99999999999999999999"]) {
      const { page } = apiParamsFor(search);
      expect(page, search).toBeLessThanOrEqual(2_147_483_647);
    }
  });

  it("offers only the three page sizes of the design system", () => {
    expect(apiParamsFor("?por_pagina=20").per_page).toBe(20);
    expect(apiParamsFor("?por_pagina=50").per_page).toBe(50);
    expect(apiParamsFor("?por_pagina=100").per_page).toBe(100);
  });

  it("ignores a page size the table does not offer when it is set from code", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const { result } = renderHook(() => usePaginationParams(), {
      wrapper: wrapperWith("?pagina=3", onUrlUpdate),
    });

    await act(async () => {
      result.current.setPerPage(30);
    });

    expect(onUrlUpdate).not.toHaveBeenCalled();
  });
});

const filterParsers = {
  busca: searchParser,
  tipo: parseAsStringLiteral(["customer", "producer"]),
};

describe("useListFilters", () => {
  it("reads only the options the screen knows", () => {
    const { result } = renderHook(() => useListFilters(filterParsers), {
      wrapper: wrapperWith("?tipo=xyz&busca=joao"),
    });

    expect(result.current.filters).toEqual({ busca: "joao", tipo: null });
    expect(result.current.activeKeys).toEqual(["busca"]);
    expect(result.current.isFiltered).toBe(true);
  });

  it("reads a search of spaces or control characters as no search", () => {
    const { result } = renderHook(() => useListFilters(filterParsers), {
      wrapper: wrapperWith("?busca=%20%20%09%00"),
    });

    expect(result.current.filters.busca).toBe("");
    expect(result.current.activeKeys).toEqual([]);
    expect(result.current.isFiltered).toBe(false);
  });

  it("trims a search from the URL, turns its control characters into spaces, and keeps at most 200 characters", () => {
    const long = "a".repeat(250);
    const trimmed = renderHook(() => useListFilters(filterParsers), {
      wrapper: wrapperWith("?busca=%20joao%0Asilva%20"),
    });
    const capped = renderHook(() => useListFilters(filterParsers), {
      wrapper: wrapperWith(`?busca=${long}`),
    });

    expect(trimmed.result.current.filters.busca).toBe("joao silva");
    expect(capped.result.current.filters.busca).toBe("a".repeat(200));
  });

  it("goes back to page 1 whenever a filter changes", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const { result } = renderHook(() => useListFilters(filterParsers), {
      wrapper: wrapperWith("?pagina=4&por_pagina=50", onUrlUpdate),
    });

    await act(async () => {
      result.current.setFilters({ tipo: "producer" });
    });

    await waitFor(() =>
      expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?por_pagina=50&tipo=producer"),
    );
  });

  it("clears every filter and the page", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const { result } = renderHook(() => useListFilters(filterParsers), {
      wrapper: wrapperWith("?pagina=4&tipo=customer&busca=joao", onUrlUpdate),
    });

    await act(async () => {
      result.current.clearFilters();
    });

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe(""));
  });
});
