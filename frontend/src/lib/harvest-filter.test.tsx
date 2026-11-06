import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import { NuqsTestingAdapter, type UrlUpdateEvent } from "nuqs/adapters/testing";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider, type ActiveCompany } from "@/lib/account/active-company-context";
import { aCompany, aHarvest } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { ALL_HARVESTS_PARAM, setDefaultHarvestId } from "./default-harvest";
import { useDefaultHarvest, useHarvestFilter } from "./harvest-filter";

const USER = "01960000-0000-7000-8000-0000000000b1";
const company = aCompany();
const scope = { userId: USER, companyId: company.id };
const older = aHarvest({ id: "01960000-0000-7000-8000-0000000000f2", name: "Milho 2025", starts_on: "2025-02-01" });
const newer = aHarvest();

function serveHarvests(rows = [newer, older]) {
  server.use(
    http.get("/harvests", ({ response }) =>
      response(200).json({ data: rows, meta: { page: 1, per_page: 100, total: rows.length } }),
    ),
  );
}

function wrapper({
  membership = { member_id: null, role: "owner", permissions: [] },
  userId = USER,
  searchParams = "",
  onUrlUpdate,
}: {
  membership?: ActiveCompany["membership"];
  userId?: string;
  searchParams?: string;
  onUrlUpdate?: (event: UrlUpdateEvent) => void;
} = {}) {
  const queryClient = createTestQueryClient();
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={queryClient}>
        <ActiveCompanyProvider value={{ company, membership, userId }}>
          <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
            {children}
          </NuqsTestingAdapter>
        </ActiveCompanyProvider>
      </QueryClientProvider>
    );
  };
}

describe("useDefaultHarvest", () => {
  it("is all harvests and ready at once when nothing was chosen", () => {
    serveHarvests();
    const { result } = renderHook(() => useDefaultHarvest(), { wrapper: wrapper() });

    expect(result.current.id).toBeNull();
    expect(result.current.ready).toBe(true);
    expect(result.current.canChoose).toBe(true);
  });

  it("uses the stored harvest of this user and company once the list confirms it", async () => {
    serveHarvests();
    setDefaultHarvestId(scope, older.id);
    setDefaultHarvestId({ ...scope, companyId: "another-company" }, newer.id);
    const { result } = renderHook(() => useDefaultHarvest(), { wrapper: wrapper() });

    await waitFor(() => expect(result.current.harvest?.name).toBe("Milho 2025"));
    expect(result.current.id).toBe(older.id);
    expect(result.current.pick([newer, older])).toBe(older);
  });

  it("falls back to all harvests when the stored one no longer exists", async () => {
    serveHarvests([newer]);
    setDefaultHarvestId(scope, "01960000-0000-7000-8000-0000000000ff");
    const { result } = renderHook(() => useDefaultHarvest(), { wrapper: wrapper() });

    await waitFor(() => expect(result.current.ready).toBe(true));
    expect(result.current.id).toBeNull();
    expect(result.current.pick([newer])).toBeUndefined();
  });

  it("offers no choice to a member who cannot read harvests", () => {
    setDefaultHarvestId(scope, older.id);
    const { result } = renderHook(() => useDefaultHarvest(), {
      wrapper: wrapper({ membership: { member_id: "m1", role: "restricted", permissions: ["contract:read"] } }),
    });

    expect(result.current.canChoose).toBe(false);
    expect(result.current.id).toBeNull();
  });

  it("follows a choice made in another tab", async () => {
    serveHarvests();
    const { result } = renderHook(() => useDefaultHarvest(), { wrapper: wrapper() });
    await waitFor(() => expect(result.current.listStatus).toBe("success"));

    act(() => {
      window.localStorage.setItem(`safra_padrao:${USER}:${company.id}`, newer.id);
      window.dispatchEvent(new StorageEvent("storage", { key: `safra_padrao:${USER}:${company.id}`, newValue: newer.id }));
    });

    expect(result.current.id).toBe(newer.id);
  });
});

describe("useHarvestFilter", () => {
  it("starts with the default and lets an explicit safra in the URL win", async () => {
    serveHarvests();
    setDefaultHarvestId(scope, older.id);
    const empty = renderHook(() => useHarvestFilter(null), { wrapper: wrapper() });
    await waitFor(() => expect(empty.result.current.ready).toBe(true));
    expect(empty.result.current.harvestId).toBe(older.id);

    const explicit = renderHook(() => useHarvestFilter(newer.id), { wrapper: wrapper() });
    expect(explicit.result.current.harvestId).toBe(newer.id);

    const all = renderHook(() => useHarvestFilter(ALL_HARVESTS_PARAM), { wrapper: wrapper() });
    expect(all.result.current.harvestId).toBeNull();
  });

  it("writes the URL value of a choice made on the screen", async () => {
    serveHarvests();
    setDefaultHarvestId(scope, older.id);
    const { result } = renderHook(() => useHarvestFilter(null), { wrapper: wrapper() });
    await waitFor(() => expect(result.current.defaultId).toBe(older.id));

    expect(result.current.toParam(null)).toBe(ALL_HARVESTS_PARAM);
    expect(result.current.toParam(older.id)).toBeNull();
    expect(result.current.toParam(newer.id)).toBe(newer.id);
    expect(result.current.shown(ALL_HARVESTS_PARAM)).toBeNull();
    expect(result.current.shown(null)).toBe(older.id);
  });

  it("keeps the URL clean when the default is all harvests", () => {
    serveHarvests();
    const { result } = renderHook(() => useHarvestFilter(null), { wrapper: wrapper() });

    expect(result.current.harvestId).toBeNull();
    expect(result.current.toParam(null)).toBeNull();
  });

  it("uses the screen's own fallback only when the default is all harvests", async () => {
    serveHarvests();
    const plain = renderHook(() => useHarvestFilter(null, { fallback: newer.id }), { wrapper: wrapper() });
    expect(plain.result.current.harvestId).toBe(newer.id);

    setDefaultHarvestId(scope, older.id);
    const chosen = renderHook(() => useHarvestFilter(null, { fallback: newer.id }), { wrapper: wrapper() });
    await waitFor(() => expect(chosen.result.current.harvestId).toBe(older.id));
  });

  it("ignores the default when the list comes from a record link", () => {
    setDefaultHarvestId(scope, older.id);
    const { result } = renderHook(() => useHarvestFilter(null, { skip: true }), { wrapper: wrapper() });

    expect(result.current.harvestId).toBeNull();
  });

  it("goes back to the first page when the default changes on an open screen", async () => {
    serveHarvests();
    const onUrlUpdate = vi.fn();
    const { result } = renderHook(() => useHarvestFilter(null), {
      wrapper: wrapper({ searchParams: "?pagina=3", onUrlUpdate }),
    });
    await waitFor(() => expect(result.current.ready).toBe(true));
    expect(onUrlUpdate).not.toHaveBeenCalled();

    act(() => setDefaultHarvestId(scope, newer.id));

    await waitFor(() => expect(result.current.harvestId).toBe(newer.id));
    await waitFor(() => expect(onUrlUpdate).toHaveBeenCalled());
    const last = onUrlUpdate.mock.calls.at(-1)?.[0] as UrlUpdateEvent;
    expect(last.searchParams.has("pagina")).toBe(false);
  });
});

describe("useHarvestFilter active keys", () => {
  it("counts the default, ignores safra=todas and clears to todas only when a default narrows", async () => {
    serveHarvests();
    setDefaultHarvestId(scope, newer.id);
    const withDefault = renderHook(() => useHarvestFilter(null), { wrapper: wrapper() });
    await waitFor(() => expect(withDefault.result.current.harvestId).toBe(newer.id));
    expect(withDefault.result.current.activeKeys(["produto"])).toEqual(["produto", "safra"]);
    expect(withDefault.result.current.clearedParam).toBe(ALL_HARVESTS_PARAM);

    const chosenAll = renderHook(() => useHarvestFilter(ALL_HARVESTS_PARAM), { wrapper: wrapper() });
    expect(chosenAll.result.current.activeKeys(["produto", "safra"])).toEqual(["produto"]);
  });
});
