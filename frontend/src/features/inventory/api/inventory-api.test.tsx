import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { harvestClosingKeys } from "@/lib/records/finance-keys";
import { harvestKeys } from "@/lib/records/harvests";
import { movementKeys } from "@/lib/records/movements";
import { productKeys } from "@/lib/records/products";
import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { WAITING_LOADS_KEY } from "@/lib/records/waiting-loads";
import {
  aHarvest,
  aMovement,
  aProduct,
  aStockBalance,
  errorBody,
  pageOf,
} from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import {
  fetchHarvestCosts,
  harvestCostKeys,
  removeHarvest,
  updateHarvest,
  useHarvestCosts,
  useRegisterHarvest,
  useRemoveHarvest,
  useUpdateHarvest,
} from "./harvests";
import {
  fetchMovement,
  fetchMovements,
  registerMovement,
  useMovement,
  useMovements,
  useRegisterMovement,
} from "./movements";
import {
  registerProduct,
  removeProduct,
  updateProduct,
  useProducts,
  useRegisterProduct,
  useRemoveProduct,
  useUpdateProduct,
} from "./products";
import { balanceIn, ownerBalancesParams, useOwnerBalances, useStockBalances } from "./stock-balances";

function wrapperWith(client = createTestQueryClient()) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
}

describe("products api", () => {
  it("registers, renames, and removes through the typed client", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.post("/products", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aProduct() });
      }),
      http.patch("/products/{id}", async ({ request, params, response }) => {
        bodies.push({ id: params.id, ...((await request.json()) as object) });
        return response(200).json({ data: aProduct({ name: "Soja nova" }) });
      }),
      http.delete("/products/{id}", ({ response }) =>
        response(200).json({ data: aProduct({ deleted_at: "2026-10-15T10:00:00Z" }) }),
      ),
    );

    await registerProduct({ name: "Soja", category: "grain", subcategory: "soybean", unit: "kilogram" });
    await expect(updateProduct("p1", { name: "Soja nova" })).resolves.toMatchObject({ name: "Soja nova" });
    await expect(removeProduct("p1")).resolves.toMatchObject({ deleted_at: "2026-10-15T10:00:00Z" });

    expect(bodies).toEqual([
      { name: "Soja", category: "grain", subcategory: "soybean", unit: "kilogram" },
      { id: "p1", name: "Soja nova" },
    ]);
  });

  it("refuses a removal with stock with the API's code", async () => {
    server.use(
      http.delete("/products/{id}", ({ response }) =>
        response(422).json(
          errorBody("product_has_stock", "O produto ainda tem estoque. Zere os saldos dele antes de remover."),
        ),
      ),
    );

    await expect(removeProduct("p1")).rejects.toMatchObject({ status: 422, code: "product_has_stock" });
  });

  it("lists with the filters and refreshes the lists after a change", async () => {
    let query = "";
    server.use(
      http.get("/products", ({ request, response }) => {
        query = new URL(request.url).search;
        return response(200).json(pageOf([aProduct()], 20));
      }),
      http.post("/products", ({ response }) => response(201).json({ data: aProduct() })),
      http.patch("/products/{id}", ({ response }) => response(200).json({ data: aProduct() })),
      http.delete("/products/{id}", ({ response }) => response(200).json({ data: aProduct() })),
    );
    const client = createTestQueryClient();
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const wrapper = wrapperWith(client);

    const list = renderHook(() => useProducts({ page: 2, per_page: 20, search: "soja", category: "grain" }), {
      wrapper,
    });
    await waitFor(() => expect(list.result.current.isSuccess).toBe(true));
    expect(query).toBe("?page=2&per_page=20&search=soja&category=grain");

    const register = renderHook(() => useRegisterProduct(), { wrapper });
    await register.result.current.mutateAsync({ name: "Soja", category: "grain", unit: "kilogram" });
    const update = renderHook(() => useUpdateProduct("01960000-0000-7000-8000-0000000000d1"), { wrapper });
    await update.result.current.mutateAsync({ name: "Soja" });
    const remove = renderHook(() => useRemoveProduct(), { wrapper });
    await remove.result.current.mutateAsync("01960000-0000-7000-8000-0000000000d1");

    expect(invalidate).toHaveBeenCalledWith({ queryKey: productKeys.lists() });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: stockBalanceKeys.all });
    expect(client.getQueryData(productKeys.detail("01960000-0000-7000-8000-0000000000d1"))).toEqual(aProduct());
  });
});

describe("harvests api", () => {
  it("reads the costs of a harvest", async () => {
    server.use(
      http.get("/harvests/{id}/costs", ({ params, response }) =>
        response(200).json({ data: { harvest_id: params.id, items: [], total: 0 } }),
      ),
    );

    await expect(fetchHarvestCosts("h1")).resolves.toEqual({ harvest_id: "h1", items: [], total: 0 });
    const { result } = renderHook(() => useHarvestCosts("h2"), { wrapper: wrapperWith() });
    await waitFor(() => expect(result.current.data?.harvest_id).toBe("h2"));
  });

  it("updates and removes, and passes the overlap code through", async () => {
    let body: unknown = null;
    server.use(
      http.patch("/harvests/{id}", async ({ request, response }) => {
        body = await request.json();
        return response(422).json(
          errorBody("harvest_overlap", "O período se sobrepõe ao da safra Soja 2024/25, da mesma cultura."),
        );
      }),
      http.delete("/harvests/{id}", ({ response }) => response(200).json({ data: aHarvest() })),
    );

    await expect(updateHarvest("h1", { starts_on: "2025-01-01" })).rejects.toMatchObject({
      code: "harvest_overlap",
    });
    expect(body).toEqual({ starts_on: "2025-01-01" });
    await expect(removeHarvest("h1")).resolves.toMatchObject({ name: "Soja 2025/26" });
  });

  it("refreshes the harvest lists after a change", async () => {
    server.use(
      http.post("/harvests", ({ response }) => response(201).json({ data: aHarvest() })),
      http.patch("/harvests/{id}", ({ response }) => response(200).json({ data: aHarvest() })),
      http.delete("/harvests/{id}", ({ response }) => response(200).json({ data: aHarvest() })),
    );
    const client = createTestQueryClient();
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const wrapper = wrapperWith(client);

    await renderHook(() => useRegisterHarvest(), { wrapper }).result.current.mutateAsync({
      name: "Soja 2025/26",
      crop: "soybean",
      starts_on: "2025-09-01",
      ends_on: "2026-04-30",
    });
    await renderHook(() => useUpdateHarvest("h1"), { wrapper }).result.current.mutateAsync({ name: "x" });
    await renderHook(() => useRemoveHarvest(), { wrapper }).result.current.mutateAsync("h1");

    expect(invalidate).toHaveBeenCalledWith({ queryKey: harvestKeys.lists() });
    expect(client.getQueryData(harvestKeys.detail("h1"))).toEqual(aHarvest());
    expect(harvestCostKeys.detail("h1")).toEqual(["harvests", "costs", "h1"]);
  });
});

describe("movements api", () => {
  it("lists with the filters and reads one movement", async () => {
    let query = "";
    server.use(
      http.get("/movements", ({ request, response }) => {
        query = new URL(request.url).search;
        return response(200).json(pageOf([aMovement()], 20));
      }),
      http.get("/movements/{id}", ({ params, response }) =>
        response(200).json({ data: aMovement({ id: String(params.id) }) }),
      ),
    );

    await fetchMovements({
      page: 1,
      per_page: 20,
      company_stock: true,
      without_harvest: true,
      from: "2026-10-01T00:00:00.000-03:00",
    });
    expect(query).toBe(
      "?page=1&per_page=20&company_stock=true&without_harvest=true&from=2026-10-01T00%3A00%3A00.000-03%3A00",
    );
    await expect(fetchMovement("m9")).resolves.toMatchObject({ id: "m9" });

    const wrapper = wrapperWith();
    const list = renderHook(() => useMovements({ page: 1 }), { wrapper });
    const one = renderHook(() => useMovement("m2"), { wrapper });
    await waitFor(() => expect(list.result.current.isSuccess && one.result.current.isSuccess).toBe(true));
    expect(one.result.current.data?.id).toBe("m2");
  });

  it("registers and refreshes the movements, the balances, the costs, the harvest closings, and the waiting loads", async () => {
    let body: unknown = null;
    server.use(
      http.post("/movements", async ({ request, response }) => {
        body = await request.json();
        return response(201).json({ negative_balances: [], data: aMovement() });
      }),
    );
    const client = createTestQueryClient();
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(() => useRegisterMovement(), { wrapper: wrapperWith(client) });

    await result.current.mutateAsync({
      kind: "entry",
      lines: [{ product_id: "p1", owner_id: null, harvest_id: null, quantity: 1_000, cost: 0 }],
    });

    expect(body).toEqual({
      kind: "entry",
      lines: [{ product_id: "p1", owner_id: null, harvest_id: null, quantity: 1_000, cost: 0 }],
    });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: movementKeys.lists() });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: stockBalanceKeys.all });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: harvestCostKeys.all });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: harvestClosingKeys.all });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: WAITING_LOADS_KEY });
  });

  it("keeps a 404 without a field as the API sent it", async () => {
    server.use(
      http.post("/movements", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );

    await expect(registerMovement({ kind: "exit", lines: [] }, "key")).rejects.toMatchObject({
      status: 404,
      code: "not_found",
      field: null,
    });
  });
});

describe("stock balances api", () => {
  it("lists the balances with the filters", async () => {
    let query = "";
    server.use(
      http.get("/stock-balances", ({ request, response }) => {
        query = new URL(request.url).search;
        return response(200).json(pageOf([aStockBalance()], 20));
      }),
    );

    const { result } = renderHook(() => useStockBalances({ page: 1, include_zero: true, owner_id: "p1" }), {
      wrapper: wrapperWith(),
    });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(query).toBe("?page=1&include_zero=true&owner_id=p1");
  });

  it("reads an owner's balances of a product for the form, and only when it can", async () => {
    const queries: string[] = [];
    server.use(
      http.get("/stock-balances", ({ request, response }) => {
        queries.push(new URL(request.url).search);
        return response(200).json(pageOf([aStockBalance({ harvest_id: null })], 100));
      }),
    );
    const wrapper = wrapperWith();

    const idle = renderHook(() => useOwnerBalances("p1", "companhia", { enabled: false }), { wrapper });
    const owned = renderHook(() => useOwnerBalances("p1", "companhia"), { wrapper });
    await waitFor(() => expect(owned.result.current.isSuccess).toBe(true));

    expect(idle.result.current.fetchStatus).toBe("idle");
    expect(queries).toEqual(["?product_id=p1&per_page=100&company_stock=true"]);
    expect(ownerBalancesParams("p1", "p9")).toEqual({ product_id: "p1", per_page: 100, owner_id: "p9" });
    expect(balanceIn(owned.result.current.data?.data, null)?.quantity).toBe(12_500_000);
    expect(balanceIn(owned.result.current.data?.data, "h1")).toBeNull();
  });
});
