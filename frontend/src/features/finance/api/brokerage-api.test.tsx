import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { CONTRACT_ID, SOY_ID, aCommission, aContract, aQualityStandard } from "../test/factories";
import { lastQuery, serveCommissions, serveNextNumbers, serveQualityStandards } from "../test/helpers";
import { useCommissions } from "./commissions";
import { useNextContractNumber, useRegisterContract, useUpdateContract } from "./contracts";
import { commissionKeys, contractNumberKeys, qualityStandardKeys, titleKeys } from "./keys";
import {
  useProductStandard,
  useQualityStandard,
  useQualityStandards,
  useUpdateQualityStandard,
} from "./quality-standards";

function wrapperWith(client = createTestQueryClient()) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
}

function invalidatedKeys(spy: ReturnType<typeof vi.spyOn>): unknown[] {
  return spy.mock.calls.map((call: unknown[]) => (call[0] as { queryKey: unknown }).queryKey);
}

describe("contract numbers", () => {
  it("asks the next number of a kind, and nothing without a kind", async () => {
    const served = serveNextNumbers({ sale: "004/2026" });
    const { result } = renderHook(
      () => ({ sale: useNextContractNumber("sale"), none: useNextContractNumber(null) }),
      { wrapper: wrapperWith() },
    );
    await waitFor(() => expect(result.current.sale.data).toBe("004/2026"));
    expect(lastQuery(served).get("kind")).toBe("sale");
    expect(served.queries).toHaveLength(1);
    expect(result.current.none.fetchStatus).toBe("idle");
  });

  it("refreshes the commissions, the contas, and the numbers after a contract changes", async () => {
    server.use(
      http.post("/contracts", ({ response }) => response(201).json({ data: aContract({ number: "004/2026" }) })),
      http.patch("/contracts/{id}", ({ response }) => response(200).json({ data: aContract() })),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(() => ({ register: useRegisterContract(), update: useUpdateContract(CONTRACT_ID) }), {
      wrapper: wrapperWith(client),
    });
    await act(() =>
      result.current.register.mutateAsync({
        kind: "sale",
        partner_id: "p",
        product_id: SOY_ID,
        quantity: 1,
        pricing: "fixed",
        payment_modality: "on_delivery",
        delivery_from: "2026-03-01",
        delivery_until: "2026-04-30",
      }),
    );
    await act(() => result.current.update.mutateAsync({ brokerage: { due_on: "2026-06-30" } }));
    const keys = invalidatedKeys(spy);
    expect(keys).toContainEqual(commissionKeys.all);
    expect(keys).toContainEqual(titleKeys.all);
    expect(keys).toContainEqual(contractNumberKeys.all);
  });
});

describe("commissions", () => {
  it("lists the commissions with their filters and totals", async () => {
    const served = serveCommissions(() => [aCommission()], { earned: 9_575, without_due_date: 0, open: 9_575, settled: 0 });
    const { result } = renderHook(
      () => useCommissions({ page: 1, per_page: 20, broker_id: "b", contract_id: "c", status: "earned", from: "2026-03-01" }),
      { wrapper: wrapperWith() },
    );
    await waitFor(() => expect(result.current.data?.meta.totals.earned).toBe(9_575));
    const query = lastQuery(served);
    expect(query.get("broker_id")).toBe("b");
    expect(query.get("contract_id")).toBe("c");
    expect(query.get("status")).toBe("earned");
    expect(query.get("from")).toBe("2026-03-01");
  });
});

describe("quality standards", () => {
  it("reads the list, one standard, and a product without one as none", async () => {
    serveQualityStandards([aQualityStandard({ product_id: SOY_ID })]);
    const { result } = renderHook(
      () => ({
        list: useQualityStandards(),
        one: useQualityStandard(SOY_ID),
        product: useProductStandard(SOY_ID),
        missing: useProductStandard("other"),
        none: useProductStandard(null),
      }),
      { wrapper: wrapperWith() },
    );
    await waitFor(() => expect(result.current.list.data?.data).toHaveLength(1));
    await waitFor(() => expect(result.current.one.data?.product_name).toBe("Soja"));
    await waitFor(() => expect(result.current.product.data?.items).toHaveLength(2));
    await waitFor(() => expect(result.current.missing.isSuccess).toBe(true));
    expect(result.current.missing.data).toBeNull();
    expect(result.current.none.fetchStatus).toBe("idle");
  });

  it("saves the whole list and refreshes the standards", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.patch("/quality-standards/{product_id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aQualityStandard({ items: [] }) });
      }),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(() => useUpdateQualityStandard(), { wrapper: wrapperWith(client) });
    await act(() => result.current.mutateAsync({ productId: SOY_ID, items: [] }));
    expect(bodies).toEqual([{ items: [] }]);
    expect(invalidatedKeys(spy)).toContainEqual(qualityStandardKeys.all);
  });
});
