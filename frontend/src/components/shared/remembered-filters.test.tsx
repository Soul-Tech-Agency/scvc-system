import { QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { unstable_createAdapterProvider as createAdapterProvider } from "nuqs/adapters/custom";
import { parseAsString, parseAsStringLiteral } from "nuqs";
import { useSearchParams } from "next/navigation";
import { useSyncExternalStore } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { CLEAR_FILTERS_LABEL, FilterBar, RESTORED_FILTERS_TEXT } from "@/components/shared/filter-bar";
import { RememberedFilters } from "@/components/shared/remembered-filters";
import { ActiveCompanyProvider, type ActiveCompany } from "@/lib/account/active-company-context";
import { ApiError } from "@/lib/api/api-error";
import { clearWithHarvest } from "@/lib/harvest-filter";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { clearRememberedFilters, rememberedFiltersKey } from "@/lib/remembered-filters";
import { usePeriodParams } from "@/lib/period";
import { clearTraversal } from "@/lib/traversal";
import { aCompany } from "@/test/factories";
import { createTestQueryClient, restrictedTo } from "@/test/render";

const live = vi.hoisted(() => {
  const listeners = new Set<() => void>();
  return {
    listeners,
    subscribe: (listener: () => void) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    params: { text: "", value: new URLSearchParams() },
  };
});

vi.mock("next/navigation", () => {
  const searchNow = () => {
    if (live.params.text !== window.location.search) {
      live.params = { text: window.location.search, value: new URLSearchParams(window.location.search) };
    }
    return live.params.value;
  };
  return {
    useRouter: () => ({ replace: vi.fn(), push: vi.fn() }),
    usePathname: () => useSyncExternalStore(live.subscribe, () => window.location.pathname),
    useSearchParams: () => useSyncExternalStore(live.subscribe, searchNow),
  };
});

const SCREEN = "/estoque/movimentos";
const USER = "01960000-0000-7000-8000-0000000000b1";
const PRODUCT = "01960000-0000-7000-8000-000000000001";
const HARVEST = "01960000-0000-7000-8000-000000000002";
const KINDS = ["entry", "exit"] as const;
const company = aCompany();
const OWNER: ActiveCompany["membership"] = { member_id: null, role: "owner", permissions: [] };

const filterParsers = {
  busca: parseAsString,
  tipo: parseAsStringLiteral(KINDS),
  produto: parseAsString,
  safra: parseAsString,
};

const UrlAdapter = createAdapterProvider(() => ({
  searchParams: useSearchParams(),
  updateUrl: (search: URLSearchParams) => window.history.replaceState(null, "", `?${search.toString()}`),
}));

const seen: string[] = [];

function List() {
  const { filters, setFilters, clearFilters, isFiltered } = useListFilters(filterParsers);
  const period = usePeriodParams({ defaultPreset: "30d", allowAll: true });
  const pagination = usePaginationParams();
  const text = [filters.tipo, filters.produto, filters.safra, period.value.preset, pagination.perPage].join(" ");
  seen.push(text);
  return (
    <>
      <FilterBar values={filters} onChange={setFilters} filterCount={2} activeCount={0} isFiltered={isFiltered} onClear={clearFilters} />
      <output>{text}</output>
      <button onClick={() => setFilters({ tipo: "entry" })}>Entradas</button>
      <button onClick={() => setFilters({ tipo: "exit" })}>Saídas</button>
      <button onClick={() => setFilters({ busca: "soja" })}>Buscar</button>
      <button onClick={() => setFilters({ safra: "todas" })}>Todas as safras</button>
      <button onClick={() => clearWithHarvest({ toParam: () => "todas" }, clearFilters, setFilters)}>Limpar com safra padrão</button>
      <button onClick={() => period.setValue({ preset: "7d", from: null, to: null })}>7 dias</button>
      <button onClick={() => pagination.setPage(3)}>Página 3</button>
      <button onClick={() => pagination.setPerPage(50)}>50 por página</button>
    </>
  );
}

function open(
  search = "",
  { userId = USER, active = company, membership = OWNER, queryClient = createTestQueryClient() } = {},
) {
  window.history.replaceState(null, "", `${SCREEN}${search}`);
  seen.length = 0;
  return render(
    <QueryClientProvider client={queryClient}>
      <ActiveCompanyProvider value={{ company: active, membership, userId }}>
        <UrlAdapter>
          <RememberedFilters>
            <List />
          </RememberedFilters>
        </UrlAdapter>
      </ActiveCompanyProvider>
    </QueryClientProvider>,
  );
}

const keyOf = (userId = USER, companyId = company.id) => rememberedFiltersKey({ userId, companyId, screen: SCREEN });
const saved = (key = keyOf()) => JSON.parse(window.localStorage.getItem(key) ?? "null") as unknown;
const save = (values: Record<string, string>, key = keyOf()) => window.localStorage.setItem(key, JSON.stringify(values));
const click = (name: string) => userEvent.click(screen.getByRole("button", { name }));
const shown = () => screen.getByRole("status").textContent;
const address = () => window.location.search;

const original = { replace: window.history.replaceState, push: window.history.pushState };

beforeEach(() => {
  for (const method of ["replaceState", "pushState"] as const) {
    const native = method === "replaceState" ? original.replace : original.push;
    window.history[method] = function patched(...args) {
      native.apply(window.history, args);
      queueMicrotask(() => act(() => live.listeners.forEach((listener) => listener())));
    };
  }
  clearTraversal();
});

afterEach(() => {
  window.history.replaceState = original.replace;
  window.history.pushState = original.push;
});

describe("RememberedFilters", () => {
  it("brings back what the person chose, before the list is drawn", async () => {
    const first = open();
    await click("Entradas");
    await waitFor(() => expect(saved()).toEqual({ tipo: "entry" }));
    first.unmount();

    open();

    await waitFor(() => expect(shown()).toBe("entry   30d 20"));
    expect(address()).toBe("?tipo=entry");
    expect(new Set(seen)).toEqual(new Set(["entry   30d 20"]));
    expect(screen.getByText(RESTORED_FILTERS_TEXT)).toBeInTheDocument();
  });

  it("remembers the period as the choice and the page size, not the search nor the page", async () => {
    open();
    await click("7 dias");
    await click("50 por página");
    await click("Buscar");
    await click("Página 3");

    await waitFor(() => expect(address()).toContain("pagina=3"));
    expect(address()).toContain("busca=soja");
    expect(saved()).toEqual({ periodo: "7d", por_pagina: "50" });
  });

  it("saves nothing when the list is only opened", async () => {
    open("?tipo=exit");

    await waitFor(() => expect(shown()).toContain("exit"));
    expect(window.localStorage).toHaveLength(0);
  });

  it("lets a link win and keeps what was saved until a filter changes", async () => {
    save({ tipo: "entry", por_pagina: "50" });
    open(`?produto=${PRODUCT}`);

    await waitFor(() => expect(shown()).toBe(` ${PRODUCT}  30d 20`));
    expect(saved()).toEqual({ tipo: "entry", por_pagina: "50" });
    expect(screen.queryByText(RESTORED_FILTERS_TEXT)).not.toBeInTheDocument();

    await click("Buscar");
    await click("Página 3");
    await waitFor(() => expect(address()).toContain("pagina=3"));
    expect(saved()).toEqual({ tipo: "entry", por_pagina: "50" });

    await click("Saídas");
    await waitFor(() => expect(saved()).toEqual({ tipo: "exit", produto: PRODUCT }));
  });

  it("forgets everything but the page size when the filters are cleared", async () => {
    save({ tipo: "entry", por_pagina: "50" });
    open();
    await waitFor(() => expect(shown()).toContain("entry"));

    await click(CLEAR_FILTERS_LABEL);

    await waitFor(() => expect(address()).toBe("?por_pagina=50"));
    expect(shown()).toBe("   30d 50");
    expect(saved()).toEqual({ por_pagina: "50" });
    expect(screen.queryByText(RESTORED_FILTERS_TEXT)).not.toBeInTheDocument();
  });

  it("takes the note away when a filter changes", async () => {
    save({ tipo: "entry" });
    open();
    expect(await screen.findByText(RESTORED_FILTERS_TEXT)).toBeInTheDocument();

    await click("Saídas");

    await waitFor(() => expect(screen.queryByText(RESTORED_FILTERS_TEXT)).not.toBeInTheDocument());
    expect(saved()).toEqual({ tipo: "exit" });
  });

  it("remembers all harvests when the person chose it", async () => {
    open();
    await click("Todas as safras");

    await waitFor(() => expect(saved()).toEqual({ safra: "todas" }));
  });

  it("remembers all harvests chosen by hand after only the search was cleared", async () => {
    open();
    await click("Buscar");
    await waitFor(() => expect(address()).toBe("?busca=soja"));
    await click(CLEAR_FILTERS_LABEL);
    await waitFor(() => expect(address()).toBe(""));

    await click("Todas as safras");

    await waitFor(() => expect(saved()).toEqual({ safra: "todas" }));
  });

  it("does not remember the all harvests that clearing writes, even when only the search was filled", async () => {
    open();
    await click("Buscar");
    await waitFor(() => expect(address()).toBe("?busca=soja"));

    await click("Limpar com safra padrão");

    await waitFor(() => expect(address()).toBe("?safra=todas"));
    expect(saved()).toBeNull();
  });

  it("gives nothing to another person or another company", async () => {
    save({ tipo: "entry" });
    const other = open("", { userId: "01960000-0000-7000-8000-0000000000b2" });
    expect(shown()).toBe("   30d 20");
    other.unmount();

    open("", { active: aCompany({ id: "01960000-0000-7000-8000-0000000000c2" }) });
    expect(shown()).toBe("   30d 20");
    await click("Saídas");
    await waitFor(() => expect(saved(keyOf(USER, "01960000-0000-7000-8000-0000000000c2"))).toEqual({ tipo: "exit" }));
    expect(saved()).toEqual({ tipo: "entry" });
  });

  it("drops the filter of a permission that was lost, without a word", async () => {
    save({ tipo: "entry", produto: PRODUCT });
    open("", { membership: restrictedTo("movement:read") });

    await waitFor(() => expect(shown()).toBe("entry   30d 20"));
    expect(address()).toBe("?tipo=entry");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("does not put the saved filters over the address that back or forward shows", async () => {
    save({ tipo: "entry" });
    window.history.replaceState(null, "", SCREEN);
    window.dispatchEvent(new PopStateEvent("popstate"));

    open();

    expect(shown()).toBe("   30d 20");
    expect(address()).toBe("");
    expect(saved()).toEqual({ tipo: "entry" });
  });

  it("drops a saved record that no longer exists and keeps the rest", async () => {
    save({ tipo: "entry", produto: PRODUCT, safra: HARVEST });
    const queryClient = createTestQueryClient();
    open("", { queryClient });
    await waitFor(() => expect(shown()).toContain(PRODUCT));

    await act(async () => {
      await queryClient.prefetchQuery({
        queryKey: ["products", "detail", PRODUCT],
        queryFn: () => Promise.reject(new ApiError({ status: 404, code: "not_found", message: "x" })),
      });
    });

    await waitFor(() => expect(shown()).toBe(`entry  ${HARVEST} 30d 20`));
    expect(saved()).toEqual({ tipo: "entry", safra: HARVEST });
    expect(screen.getByText(RESTORED_FILTERS_TEXT)).toBeInTheDocument();
  });

  it.each(["{", "[]", '"x"', '{"tipo":7}', '{"produto":"Maria Souza"}'])("ignores a damaged value: %s", (raw) => {
    window.localStorage.setItem(keyOf(), raw);

    open();

    expect(shown()).toBe("   30d 20");
    expect(address()).toBe("");
  });

  it("opens the list when the browser refuses the storage", async () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("refused");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("refused");
    });
    open();

    await click("Entradas");

    await waitFor(() => expect(address()).toBe("?tipo=entry"));
    expect(shown()).toBe("entry   30d 20");
  });

  it("opens the list when the browser refuses to change the address", async () => {
    save({ tipo: "entry" });
    window.history.replaceState(null, "", SCREEN);
    const patched = window.history.replaceState;
    let refused = false;
    window.history.replaceState = function refusing(...args) {
      if (String(args[2]).includes("tipo=entry")) {
        refused = true;
        throw new Error("refused");
      }
      patched.apply(window.history, args);
    };

    open();

    expect(await screen.findByRole("status")).toHaveTextContent("30d 20");
    expect(refused).toBe(true);
    expect(saved()).toEqual({ tipo: "entry" });
  });

  it("clears the filters of everyone in the browser and nothing else", () => {
    save({ tipo: "entry" });
    save({ tipo: "exit" }, keyOf("another"));
    window.localStorage.setItem("active_company_id", company.id);

    clearRememberedFilters();

    expect(Object.keys(window.localStorage)).toEqual(["active_company_id"]);
  });
});
