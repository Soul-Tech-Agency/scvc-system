import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import { CONTRACT_NOTICES_KEY, useContractNoticesQuery } from "@/lib/records/contract-notices";
import { useWaitingLoadsQuery } from "@/lib/records/waiting-loads";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import {
  CONTRACT_ID,
  HARVEST_ID,
  LINK_ID,
  PURCHASE_ID,
  SALE_CONTRACT_ID,
  SALE_ID,
  SOY_ID,
  aBoardPrice,
  aContract,
  aContractLink,
  aFixation,
  aPurchase,
  aSale,
  sacks,
} from "../test/factories";
import { dayParams, inEffectParams, useBoardPricesOfDay, useRegisterBoardPrice, useRemoveBoardPrice } from "./board-prices";
import { linksParams, useContractLinks, useRegisterContractLink, useRemoveContractLink, useUpdateContractLink } from "./contract-links";
import {
  RemovedContractError,
  candidateParams,
  useCloseContract,
  useContract,
  useContracts,
  useRegisterContract,
  useRemoveContract,
  useRestoreContract,
  useUpdateContract,
} from "./contracts";
import { useContractFixations, useRegisterFixation, useRemoveFixation } from "./fixations";
import {
  boardPriceKeys,
  contractKeys,
  contractLinkKeys,
  contractNumberKeys,
  fixationKeys,
  saleKeys,
  titleKeys,
} from "./keys";
import { usePurchases, useUpdatePurchase } from "./purchases";
import { useCancelSale, useSales, useSetSaleAllocations } from "./sales";
import { isNotFound } from "../lib/page-errors";

function wrapperWith(client = createTestQueryClient()) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
}

function invalidatedKeys(spy: ReturnType<typeof vi.spyOn>): unknown[] {
  return spy.mock.calls.map((call: unknown[]) => (call[0] as { queryKey: unknown }).queryKey);
}

describe("commercial query parameters", () => {
  it("builds the lists the screens need", () => {
    expect(inEffectParams("2026-03-10T14:00:00.000-03:00")).toEqual({
      in_effect_at: "2026-03-10T14:00:00.000-03:00",
      per_page: 100,
    });
    expect(dayParams(SOY_ID, "2026-03-10")).toEqual({ product_id: SOY_ID, in_effect_on: "2026-03-10", per_page: 100 });
    expect(candidateParams({ kind: "purchase", productId: SOY_ID, harvestId: HARVEST_ID, partnerId: null })).toEqual({
      kind: "purchase",
      status: "open",
      per_page: 100,
      product_id: SOY_ID,
      harvest_id: HARVEST_ID,
    });
    expect(linksParams({ id: SALE_CONTRACT_ID, kind: "sale" })).toEqual({ per_page: 100, sale_contract_id: SALE_CONTRACT_ID });
    expect(linksParams({ id: CONTRACT_ID, kind: "purchase" })).toEqual({ per_page: 100, purchase_contract_id: CONTRACT_ID });
  });
});

describe("commercial reads", () => {
  it("reads contracts, the lousa of a day, fixations, links, and the deliveries of a contract", async () => {
    const queries: string[] = [];
    server.use(
      http.get("/contracts", ({ request, response }) => {
        queries.push(new URL(request.url).search);
        return response(200).json({ data: [aContract()], meta: { page: 1, per_page: 20, total: 1 } });
      }),
      http.get("/contracts/{id}", ({ response }) => response(200).json({ data: aContract() })),
      http.get("/board-prices", ({ request, response }) => {
        queries.push(new URL(request.url).search);
        return response(200).json({ data: [aBoardPrice()], meta: { page: 1, per_page: 100, total: 1 } });
      }),
      http.get("/fixations", ({ request, response }) => {
        queries.push(new URL(request.url).search);
        return response(200).json({ data: [aFixation()], meta: { page: 1, per_page: 100, total: 1 } });
      }),
      http.get("/contract-links", ({ request, response }) => {
        queries.push(new URL(request.url).search);
        return response(200).json({ data: [aContractLink()], meta: { page: 1, per_page: 100, total: 1 } });
      }),
      http.get("/purchases", ({ request, response }) => {
        queries.push(new URL(request.url).search);
        return response(200).json({ data: [aPurchase()], meta: { page: 1, per_page: 10, total: 1 } });
      }),
      http.get("/sales", ({ request, response }) => {
        queries.push(new URL(request.url).search);
        return response(200).json({ data: [aSale()], meta: { page: 1, per_page: 10, total: 1 } });
      }),
    );
    const wrapper = wrapperWith();
    const hooks = renderHook(
      () => ({
        list: useContracts({ status: "open", page: 1, per_page: 20 }),
        one: useContract(CONTRACT_ID),
        day: useBoardPricesOfDay(SOY_ID, "2026-03-10"),
        none: useBoardPricesOfDay(null, "2026-03-10"),
        fixations: useContractFixations(SALE_CONTRACT_ID),
        links: useContractLinks({ id: SALE_CONTRACT_ID, kind: "sale" }),
        purchases: usePurchases({ contract_id: CONTRACT_ID, per_page: 10 }),
        sales: useSales({ contract_id: SALE_CONTRACT_ID, per_page: 10 }),
      }),
      { wrapper },
    );
    await waitFor(() => expect(hooks.result.current.sales.isSuccess).toBe(true));
    await waitFor(() => expect(hooks.result.current.list.data?.meta.total).toBe(1));
    await waitFor(() => expect(hooks.result.current.one.data?.id).toBe(CONTRACT_ID));
    await waitFor(() => expect(hooks.result.current.day.data?.data).toHaveLength(1));
    expect(hooks.result.current.none.fetchStatus).toBe("idle");
    await waitFor(() => expect(hooks.result.current.fixations.isSuccess).toBe(true));
    await waitFor(() => expect(hooks.result.current.links.isSuccess).toBe(true));
    await waitFor(() => expect(hooks.result.current.purchases.isSuccess).toBe(true));
    expect(queries).toEqual(
      expect.arrayContaining([
        "?status=open&page=1&per_page=20",
        `?product_id=${SOY_ID}&in_effect_on=2026-03-10&per_page=100`,
        `?contract_id=${SALE_CONTRACT_ID}&per_page=100`,
        `?per_page=100&sale_contract_id=${SALE_CONTRACT_ID}`,
        `?contract_id=${CONTRACT_ID}&per_page=10`,
      ]),
    );
  });
});

describe("commercial mutations", () => {
  it("refreshes the lousa and what it may have priced", async () => {
    server.use(
      http.post("/board-prices", ({ response }) => response(201).json({ data: aBoardPrice() })),
      http.delete("/board-prices/{id}", ({ response }) => response(200).json({ data: aBoardPrice() })),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(() => ({ post: useRegisterBoardPrice(), remove: useRemoveBoardPrice() }), {
      wrapper: wrapperWith(client),
    });
    await result.current.post.mutateAsync({ product_id: SOY_ID, price_per_sack: 12_000, effective_at: "2026-03-10T08:00:00-03:00" });
    expect(invalidatedKeys(spy)).toEqual(
      expect.arrayContaining([boardPriceKeys.all, saleKeys.all, titleKeys.all]),
    );
    spy.mockClear();
    await result.current.remove.mutateAsync("bp");
    await waitFor(() => expect(invalidatedKeys(spy)).toEqual([boardPriceKeys.all]));
  });

  it("registers, updates, closes, and removes contracts", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.post("/contracts", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aContract() });
      }),
      http.patch("/contracts/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aContract({ notes: "Nº 15" }) });
      }),
      http.post("/contracts/{id}/close", ({ response }) => response(200).json({ data: aContract({ status: "closed" }) })),
      http.delete("/contracts/{id}", ({ response }) => response(200).json({ data: aContract() })),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(
      () => ({
        register: useRegisterContract(),
        update: useUpdateContract(CONTRACT_ID),
        close: useCloseContract(),
        remove: useRemoveContract(),
      }),
      { wrapper: wrapperWith(client) },
    );
    await result.current.register.mutateAsync({
      kind: "purchase",
      partner_id: "p",
      product_id: SOY_ID,
      harvest_id: HARVEST_ID,
      quantity: sacks(500),
      pricing: "fixed",
      price_per_sack: 6_000,
      payment_modality: "on_delivery",
      delivery_from: "2026-03-01",
      delivery_until: "2026-04-30",
    });
    expect(client.getQueryData(contractKeys.detail(CONTRACT_ID))).toMatchObject({ id: CONTRACT_ID });
    await result.current.update.mutateAsync({ notes: "Nº 15" });
    expect(client.getQueryData(contractKeys.detail(CONTRACT_ID))).toMatchObject({ notes: "Nº 15" });
    expect(invalidatedKeys(spy)).toEqual(
      expect.arrayContaining([contractKeys.lists(), contractLinkKeys.all, CONTRACT_NOTICES_KEY]),
    );
    spy.mockClear();
    await result.current.close.mutateAsync({ id: CONTRACT_ID });
    await waitFor(() =>
      expect(invalidatedKeys(spy)).toEqual(expect.arrayContaining([contractKeys.all, contractLinkKeys.all, titleKeys.all])),
    );
    spy.mockClear();
    await result.current.remove.mutateAsync({ id: CONTRACT_ID, reason: "Digitado duas vezes." });
    await waitFor(() => expect(invalidatedKeys(spy)).toEqual(expect.arrayContaining([contractKeys.all, contractLinkKeys.all])));
    expect(bodies).toHaveLength(2);
  });

  it("is not found by who reads a contract to use it, once it was removed", async () => {
    const removed = aContract({ deleted_at: "2027-01-10T15:00:00Z", removal_reason: "Digitado duas vezes." });
    server.use(http.get("/contracts/{id}", ({ response }) => response(200).json({ data: removed })));
    const { result } = renderHook(() => useContract(CONTRACT_ID), { wrapper: wrapperWith() });
    await waitFor(() => expect(result.current.isError).toBe(true));
    expect(result.current.data).toBeUndefined();
    expect(isNotFound(result.current.error)).toBe(true);
    expect(result.current.error).toBeInstanceOf(RemovedContractError);
    expect(result.current.error).toHaveProperty("contract", removed);
  });

  it("comes back with its version, and the lists and the next number are read again", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.post("/contracts/{id}/restore", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aContract({ version: 4 }) });
      }),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(() => useRestoreContract(), { wrapper: wrapperWith(client) });
    await result.current.mutateAsync({ id: CONTRACT_ID, version: 3 });
    expect(bodies).toEqual([{ version: 3 }]);
    expect(client.getQueryData(contractKeys.detail(CONTRACT_ID))).toMatchObject({ version: 4 });
    expect(invalidatedKeys(spy)).toEqual(expect.arrayContaining([contractKeys.all, contractNumberKeys.all]));
  });

  it("reads the bell's cards of contracts again, once, after each action on a contract or on its loads", async () => {
    const reads = { notices: 0, loads: 0 };
    server.use(
      http.get("/contracts/notices", ({ response }) => {
        reads.notices += 1;
        return response(200).json({ data: [] });
      }),
      http.get("/sales", ({ response }) => {
        reads.loads += 1;
        return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } });
      }),
      http.post("/contracts", ({ response }) => response(201).json({ data: aContract() })),
      http.patch("/contracts/{id}", ({ response }) => response(200).json({ data: aContract() })),
      http.post("/contracts/{id}/close", ({ response }) => response(200).json({ data: aContract({ status: "closed" }) })),
      http.delete("/contracts/{id}", ({ response }) => response(200).json({ data: aContract() })),
      http.post("/contracts/{id}/restore", ({ response }) => response(200).json({ data: aContract() })),
      http.post("/sales/{id}/cancel", ({ response }) => response(200).json({ data: aSale({ status: "canceled" }) })),
      http.put("/sales/{id}/allocations", ({ response }) => response(200).json({ data: aSale() })),
      http.patch("/purchases/{id}", ({ response }) => response(200).json({ data: aPurchase() })),
    );
    const { result } = renderHook(
      () => ({
        notices: useContractNoticesQuery(true, false),
        loads: useWaitingLoadsQuery(true, false),
        register: useRegisterContract(),
        update: useUpdateContract(CONTRACT_ID),
        close: useCloseContract(),
        remove: useRemoveContract(),
        restore: useRestoreContract(),
        cancelSale: useCancelSale(),
        splitSale: useSetSaleAllocations(SALE_ID),
        pricePurchase: useUpdatePurchase(PURCHASE_ID),
      }),
      { wrapper: wrapperWith() },
    );
    await waitFor(() => expect(result.current.notices.isSuccess && result.current.loads.isSuccess).toBe(true));
    const { register, update, close, remove, restore, cancelSale, splitSale, pricePurchase } = result.current;
    const actions = [
      () => update.mutateAsync({ notes: "Nº 15" }),
      () => close.mutateAsync({ id: CONTRACT_ID }),
      () => remove.mutateAsync({ id: CONTRACT_ID, reason: "Digitado duas vezes." }),
      () => restore.mutateAsync({ id: CONTRACT_ID, version: 3 }),
      () => cancelSale.mutateAsync({ id: SALE_ID }),
      () => splitSale.mutateAsync({ version: 3, allocations: [] }),
      () => pricePurchase.mutateAsync({ price_per_sack: 6_000 }),
    ];
    for (const [index, send] of actions.entries()) {
      await send();
      expect(reads).toEqual({ notices: index + 2, loads: index + 2 });
    }

    await register.mutateAsync({
      kind: "sale",
      partner_id: "p",
      product_id: SOY_ID,
      harvest_id: HARVEST_ID,
      quantity: sacks(500),
      pricing: "fixed",
      price_per_sack: 12_000,
      payment_modality: "on_delivery",
      delivery_from: "2026-03-01",
      delivery_until: "2026-04-30",
    });
    expect(reads.loads).toBe(actions.length + 2);
  });

  it("refreshes the contract, its sales and its receivable after a fixation", async () => {
    server.use(
      http.post("/fixations", ({ response }) => response(201).json({ data: aFixation() })),
      http.delete("/fixations/{id}", ({ response }) => response(200).json({ data: aFixation() })),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(() => ({ register: useRegisterFixation(), remove: useRemoveFixation() }), {
      wrapper: wrapperWith(client),
    });
    await result.current.register.mutateAsync({
      contract_id: SALE_CONTRACT_ID,
      quantity: sacks(1_000),
      price_per_sack: 13_000,
      fixed_on: "2026-03-10",
    });
    expect(invalidatedKeys(spy)).toEqual(
      expect.arrayContaining([fixationKeys.all, contractKeys.all, saleKeys.all, titleKeys.all]),
    );
    spy.mockClear();
    await result.current.remove.mutateAsync({ id: "f1", reason: "Preço digitado errado." });
    await waitFor(() => expect(invalidatedKeys(spy)).toContainEqual(fixationKeys.all));
  });

  it("refreshes both contracts after a link changes, and the permissions after a 403", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.post("/contract-links", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aContractLink() });
      }),
      http.patch("/contract-links/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aContractLink() });
      }),
      http.delete("/contract-links/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(
      () => ({ register: useRegisterContractLink(), update: useUpdateContractLink(), remove: useRemoveContractLink() }),
      { wrapper: wrapperWith(client) },
    );
    await result.current.register.mutateAsync({
      sale_contract_id: SALE_CONTRACT_ID,
      purchase_contract_id: CONTRACT_ID,
      quantity: sacks(500),
    });
    await result.current.update.mutateAsync({ id: LINK_ID, quantity: sacks(300) });
    expect(bodies).toEqual([
      { sale_contract_id: SALE_CONTRACT_ID, purchase_contract_id: CONTRACT_ID, quantity: sacks(500) },
      { quantity: sacks(300) },
    ]);
    expect(invalidatedKeys(spy)).toEqual(expect.arrayContaining([contractLinkKeys.all, contractKeys.all]));
    spy.mockClear();
    await expect(result.current.remove.mutateAsync(LINK_ID)).rejects.toMatchObject({ status: 403 });
    await waitFor(() => expect(invalidatedKeys(spy)).toContainEqual(companyKeys.all));
  });
});
