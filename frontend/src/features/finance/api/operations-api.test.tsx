import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import { movementKeys } from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import {
  CONTRACT_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  SALE_ID,
  SOY_ID,
  WITHDRAWAL_ID,
  aPurchase,
  aSale,
  aWithdrawal,
  sacks,
} from "../test/factories";
import {
  companyWithdrawalKeys,
  contractKeys,
  fixationKeys,
  purchaseKeys,
  saleKeys,
  titleKeys,
  withdrawalKeys,
} from "./keys";
import {
  PENDING_PURCHASES_PARAMS,
  usePendingPurchaseCount,
  useRegisterPurchase,
  useUpdatePurchase,
} from "./purchases";
import { PENDING_SALES_PARAMS, useCancelSale, usePendingSaleCount, useUpdateSale } from "./sales";
import { useCancelWithdrawal, useUpdateWithdrawal, useWithdrawals } from "./withdrawals";

function wrapperWith(client = createTestQueryClient()) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
}

function invalidatedKeys(spy: ReturnType<typeof vi.spyOn>): unknown[] {
  return spy.mock.calls.map((call: unknown[]) => (call[0] as { queryKey: unknown }).queryKey);
}

describe("operation reads", () => {
  it("counts what waits and lists the withdrawals", async () => {
    const queries: string[] = [];
    const page = (total: number) => ({ page: 1, per_page: 1, total });
    server.use(
      http.get("/purchases", ({ request, response }) => {
        queries.push(`purchases${new URL(request.url).search}`);
        return response(200).json({ data: [], meta: page(2) });
      }),
      http.get("/sales", ({ request, response }) => {
        queries.push(`sales${new URL(request.url).search}`);
        return response(200).json({ data: [], meta: page(4) });
      }),
      http.get("/withdrawals", ({ request, response }) => {
        queries.push(`withdrawals${new URL(request.url).search}`);
        return response(200).json({ data: [aWithdrawal()], meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    const { result } = renderHook(
      () => ({
        purchases: usePendingPurchaseCount(),
        sales: usePendingSaleCount(),
        withdrawals: useWithdrawals({ producer_id: PRODUCER_ID, page: 1, per_page: 20 }),
      }),
      { wrapper: wrapperWith() },
    );
    await waitFor(() => expect(result.current.purchases.data).toBe(2));
    await waitFor(() => expect(result.current.sales.data).toBe(4));
    await waitFor(() => expect(result.current.withdrawals.data?.data[0]?.id).toBe(WITHDRAWAL_ID));
    expect(PENDING_PURCHASES_PARAMS).toEqual({ status: "pending", page: 1, per_page: 1 });
    expect(PENDING_SALES_PARAMS).toEqual({ status: "pending", page: 1, per_page: 1 });
    expect(queries).toEqual(
      expect.arrayContaining([
        "purchases?status=pending&page=1&per_page=1",
        "sales?status=pending&page=1&per_page=1",
        `withdrawals?producer_id=${PRODUCER_ID}&page=1&per_page=20`,
      ]),
    );
  });
});

describe("operation mutations", () => {
  it("registers and prices a purchase and refreshes the stock and the money", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.post("/purchases", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ negative_balances: [], data: aPurchase({ stock_movement_id: null }) });
      }),
      http.patch("/purchases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aPurchase() });
      }),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(() => ({ register: useRegisterPurchase(), update: useUpdatePurchase(PURCHASE_ID) }), {
      wrapper: wrapperWith(client),
    });
    await result.current.register.mutateAsync({
      producer_id: PRODUCER_ID,
      product_id: SOY_ID,
      quantity: sacks(200),
      purchased_on: "2026-03-10",
    });
    expect(client.getQueryData(purchaseKeys.detail(PURCHASE_ID))).toMatchObject({ id: PURCHASE_ID });
    expect(invalidatedKeys(spy)).toEqual(
      expect.arrayContaining([
        purchaseKeys.all,
        titleKeys.all,
        contractKeys.all,
        movementKeys.all,
        stockBalanceKeys.all,
      ]),
    );
    spy.mockClear();
    await result.current.update.mutateAsync({ contract: { contract_id: CONTRACT_ID } });
    expect(invalidatedKeys(spy)).toEqual(expect.arrayContaining([purchaseKeys.all, titleKeys.all]));
    expect(bodies[1]).toEqual({ contract: { contract_id: CONTRACT_ID } });
  });

  it("prices and cancels a sale and refreshes its fixations", async () => {
    const calls: string[] = [];
    server.use(
      http.patch("/sales/{id}", async ({ request, response }) => {
        calls.push(`PATCH ${JSON.stringify(await request.json())}`);
        return response(200).json({ data: aSale() });
      }),
      http.post("/sales/{id}/cancel", async ({ params, request, response }) => {
        calls.push(`cancel ${String(params.id)} ${await request.text()}`);
        return response(200).json({ data: aSale({ status: "canceled" }) });
      }),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(() => ({ update: useUpdateSale(SALE_ID), cancel: useCancelSale() }), {
      wrapper: wrapperWith(client),
    });
    await result.current.update.mutateAsync({ buyer_id: "b1", price_per_sack: 5_800 });
    expect(invalidatedKeys(spy)).toEqual(
      expect.arrayContaining([saleKeys.all, titleKeys.all, contractKeys.all, fixationKeys.all]),
    );
    spy.mockClear();
    await result.current.cancel.mutateAsync({ id: SALE_ID });
    expect(invalidatedKeys(spy)).toEqual(expect.arrayContaining([saleKeys.all, companyWithdrawalKeys.all]));
    await result.current.cancel.mutateAsync({ id: SALE_ID, answer: { purpose: "sample", reason: "Amostra" } });
    expect(calls).toEqual([
      `PATCH {"buyer_id":"b1","price_per_sack":5800}`,
      `cancel ${SALE_ID} `,
      `cancel ${SALE_ID} {"purpose":"sample","reason":"Amostra"}`,
    ]);
  });

  it("sets the fee, stops charging a withdrawal, and refreshes the permissions after a 403", async () => {
    server.use(
      http.patch("/withdrawals/{id}", ({ response }) => response(200).json({ data: aWithdrawal() })),
      http.post("/withdrawals/{id}/cancel", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(
      () => ({ update: useUpdateWithdrawal(WITHDRAWAL_ID), cancel: useCancelWithdrawal() }),
      { wrapper: wrapperWith(client) },
    );
    await result.current.update.mutateAsync({ fee_per_sack: 300 });
    expect(invalidatedKeys(spy)).toEqual(expect.arrayContaining([withdrawalKeys.all, titleKeys.all]));
    spy.mockClear();
    await expect(result.current.cancel.mutateAsync(WITHDRAWAL_ID)).rejects.toMatchObject({ status: 403 });
    await waitFor(() => expect(invalidatedKeys(spy)).toContainEqual(companyKeys.all));
  });
});
