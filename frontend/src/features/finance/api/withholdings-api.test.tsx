import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { PRODUCER_ID, PURCHASE_ID, aPurchase, aTitle } from "../test/factories";
import {
  FUNRURAL_ID,
  aProducerTax,
  aTotal,
  aWithheldAmount,
  aWithholdingTax,
  anUpdate,
  producerWithholdings,
  serveProducerWithholdings,
  servePurchaseWithholdings,
  serveWithholdingTaxes,
} from "../test/withholdings";
import { producerWithholdingKeys, purchaseWithholdingKeys, titleKeys, withholdingTaxKeys } from "./keys";
import { useUpdatePurchase } from "./purchases";
import { useTitle, useUpdateTitle } from "./titles";
import {
  useProducerWithholdings,
  usePurchaseWithholdings,
  useRegisterWithholdingTax,
  useRemoveWithholdingTax,
  useUpdateProducerWithholdings,
  useUpdateWithholdingTax,
  useWithholdingTax,
  useWithholdingTaxes,
} from "./withholdings";

function wrapperWith(client = createTestQueryClient()) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
}

function invalidatedKeys(spy: ReturnType<typeof vi.spyOn>): unknown[] {
  return spy.mock.calls.map((call: unknown[]) => (call[0] as { queryKey: unknown }).queryKey);
}

describe("withholding reads", () => {
  it("lists the taxes, reads one, the period's withholdings, and a producer's settings", async () => {
    const taxes = serveWithholdingTaxes([aWithholdingTax(), aWithholdingTax({ id: "t2", name: "PIS", active: false })]);
    const list = servePurchaseWithholdings(() => [aWithheldAmount()], [aTotal()]);
    const producer = serveProducerWithholdings(() => producerWithholdings([aProducerTax()]));
    const { result } = renderHook(
      () => ({
        taxes: useWithholdingTaxes({ page: 1, per_page: 100, active: false }),
        tax: useWithholdingTax(FUNRURAL_ID),
        list: usePurchaseWithholdings({ from: "2026-03-01", to: "2026-03-31", status: "reverted", page: 1, per_page: 20 }),
        producer: useProducerWithholdings(PRODUCER_ID),
        none: useProducerWithholdings(null),
      }),
      { wrapper: wrapperWith() },
    );
    await waitFor(() => expect(result.current.list.data?.meta.totals).toEqual([aTotal()]));
    await waitFor(() => expect(result.current.taxes.data?.data.map((tax) => tax.name)).toEqual(["PIS"]));
    await waitFor(() => expect(result.current.tax.data?.name).toBe("Funrural"));
    await waitFor(() => expect(result.current.producer.data?.taxes).toHaveLength(1));
    expect(result.current.none.fetchStatus).toBe("idle");
    expect(taxes.queries[0]?.get("active")).toBe("false");
    expect(Object.fromEntries(list.queries[0] ?? [])).toMatchObject({
      from: "2026-03-01",
      to: "2026-03-31",
      status: "reverted",
    });
    expect(producer.queries).toHaveLength(1);
  });

  it("reads a payable with its partner's payment account", async () => {
    server.use(
      http.get("/titles/{id}", ({ response }) =>
        response(200).json({
          data: aTitle({
            partner_payment_account: {
              method: "pix",
              pix: { key_type: "phone", key: "+5514999991111" },
              bank_account: null,
              holder: null,
              notes: null,
            },
          }),
        }),
      ),
    );
    const { result } = renderHook(() => useTitle("t1"), { wrapper: wrapperWith() });
    await waitFor(() => expect(result.current.data?.partner_payment_account?.method).toBe("pix"));
  });
});

describe("withholding writes", () => {
  it("registers, changes, and removes a tax, refreshing what shows them", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.post("/withholding-taxes", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aWithholdingTax() });
      }),
      http.patch("/withholding-taxes/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json(anUpdate(aWithholdingTax({ active: false })));
      }),
      http.delete("/withholding-taxes/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aWithholdingTax() });
      }),
    );
    const client = createTestQueryClient();
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(
      () => ({ register: useRegisterWithholdingTax(), update: useUpdateWithholdingTax(), remove: useRemoveWithholdingTax() }),
      { wrapper: wrapperWith(client) },
    );
    await result.current.register.mutateAsync({
      name: "Funrural",
      rate: "1.63",
      withheld_by_default: true,
      payee_id: "p1",
      due_day: 20,
      active: true,
    });
    expect(client.getQueryData(withholdingTaxKeys.detail(FUNRURAL_ID))).toMatchObject({ name: "Funrural" });
    await result.current.update.mutateAsync({ id: FUNRURAL_ID, body: { active: false } });
    expect(client.getQueryData(withholdingTaxKeys.detail(FUNRURAL_ID))).toMatchObject({ active: false });
    await result.current.remove.mutateAsync({ id: FUNRURAL_ID, reason: "Cadastrado em dobro" });
    expect(bodies.slice(1)).toEqual([{ active: false }, { reason: "Cadastrado em dobro" }]);
    expect(invalidatedKeys(invalidate)).toEqual(
      expect.arrayContaining([withholdingTaxKeys.lists(), producerWithholdingKeys.all, purchaseWithholdingKeys.all]),
    );
  });

  it("answers the months a due date change redid and kept, caching the tax", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.patch("/withholding-taxes/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json(
          anUpdate(aWithholdingTax({ due_day_adjustment: "none" }), { months_recalculated: 3, months_kept: 2 }),
        );
      }),
    );
    const client = createTestQueryClient();
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(() => useUpdateWithholdingTax(), { wrapper: wrapperWith(client) });
    await result.current.mutateAsync({ id: FUNRURAL_ID, body: { name: "Funrural PF" } });
    expect(invalidatedKeys(invalidate)).not.toContainEqual(titleKeys.all);
    const answer = await result.current.mutateAsync({ id: FUNRURAL_ID, body: { due_day_adjustment: "none" } });
    expect(bodies).toEqual([{ name: "Funrural PF" }, { due_day_adjustment: "none" }]);
    expect(answer.meta).toEqual({ months_recalculated: 3, months_kept: 2 });
    expect(client.getQueryData(withholdingTaxKeys.detail(FUNRURAL_ID))).toMatchObject({ due_day_adjustment: "none" });
    expect(invalidatedKeys(invalidate)).toContainEqual(titleKeys.all);
    invalidate.mockClear();
    await result.current.mutateAsync({ id: FUNRURAL_ID, body: { due_day: 18 } });
    expect(invalidatedKeys(invalidate)).toContainEqual(titleKeys.all);
  });

  it("saves a producer's settings into the cache the purchase form reads", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.patch("/producer-withholdings/{producer_id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: producerWithholdings([aProducerTax({ setting: false, withheld: false })]) });
      }),
    );
    const client = createTestQueryClient();
    const { result } = renderHook(() => useUpdateProducerWithholdings(PRODUCER_ID), { wrapper: wrapperWith(client) });
    await result.current.mutateAsync({ taxes: [{ tax_id: FUNRURAL_ID, withheld: false }] });
    expect(bodies).toEqual([{ taxes: [{ tax_id: FUNRURAL_ID, withheld: false }] }]);
    expect(client.getQueryData(producerWithholdingKeys.detail(PRODUCER_ID))).toMatchObject({
      taxes: [{ setting: false, withheld: false }],
    });
  });

  it("refreshes the period's withholdings when a purchase or a conta changes", async () => {
    server.use(
      http.patch("/purchases/{id}", ({ response }) => response(200).json({ data: aPurchase() })),
      http.patch("/titles/{id}", ({ response }) => response(200).json({ data: { ...aTitle(), warnings: [] } })),
    );
    const client = createTestQueryClient();
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(
      () => ({ purchase: useUpdatePurchase(PURCHASE_ID), title: useUpdateTitle("t1") }),
      { wrapper: wrapperWith(client) },
    );
    await result.current.purchase.mutateAsync({ withholding_tax_ids: [] });
    await result.current.title.mutateAsync({ description: "Outra" });
    const keys = invalidatedKeys(invalidate);
    expect(keys.filter((key) => JSON.stringify(key) === JSON.stringify(purchaseWithholdingKeys.all))).toHaveLength(2);
    expect(keys).toEqual(expect.arrayContaining([titleKeys.all]));
  });
});
