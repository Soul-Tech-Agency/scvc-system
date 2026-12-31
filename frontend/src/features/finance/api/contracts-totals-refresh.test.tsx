import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { CONTRACT_ID, HARVEST_ID, SALE_CONTRACT_ID, SOY_ID, SALE_ID, aContract, aFixation, aSale, sacks } from "../test/factories";
import { useCloseContract, useRegisterContract, useRemoveContract, useUpdateContract } from "./contracts";
import { useRegisterFixation } from "./fixations";
import { contractsTotalsKeys, farmPositionKeys } from "./keys";
import { useUpdateSale } from "./sales";

const PARAMS = { status: "open" } as const;
const KEY = contractsTotalsKeys.list(PARAMS);
const FARM_KEY = farmPositionKeys.contracts(HARVEST_ID);
const PRODUCTION_KEY = farmPositionKeys.production(HARVEST_ID);

function seeded() {
  const client = createTestQueryClient();
  client.setQueryData(KEY, { company_kind: "grain_merchant", groups: [] });
  client.setQueryData(FARM_KEY, []);
  client.setQueryData(PRODUCTION_KEY, { rows: [] });
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  return { client, wrapper };
}

function stale(client: ReturnType<typeof seeded>["client"]) {
  return [KEY, FARM_KEY].every((key) => client.getQueryState(key)?.isInvalidated === true);
}

describe("the contracts totals and the farm's position follow the contracts", () => {
  it("is refreshed by close, remove, update and register", async () => {
    server.use(
      http.post("/contracts", ({ response }) => response(201).json({ data: aContract() })),
      http.patch("/contracts/{id}", ({ response }) => response(200).json({ data: aContract() })),
      http.post("/contracts/{id}/close", ({ response }) => response(200).json({ data: aContract({ status: "closed" }) })),
      http.delete("/contracts/{id}", ({ response }) => response(200).json({ data: aContract() })),
    );
    for (const run of ["close", "remove", "update", "register"] as const) {
      const { client, wrapper } = seeded();
      const { result } = renderHook(
        () => ({
          register: useRegisterContract(),
          update: useUpdateContract(CONTRACT_ID),
          close: useCloseContract(),
          remove: useRemoveContract(),
        }),
        { wrapper },
      );
      expect(stale(client)).toBe(false);
      if (run === "close") await result.current.close.mutateAsync({ id: CONTRACT_ID });
      if (run === "remove") await result.current.remove.mutateAsync({ id: CONTRACT_ID, reason: "Digitado duas vezes." });
      if (run === "update") await result.current.update.mutateAsync({ notes: "x" });
      if (run === "register") {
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
      }
      await waitFor(() => expect(stale(client)).toBe(true));
    }
  });

  it("is refreshed by a sale's price or contract, without reading the farm's production again (#114)", async () => {
    server.use(http.patch("/sales/{id}", ({ response }) => response(200).json({ data: aSale() })));
    const { client, wrapper } = seeded();
    const { result } = renderHook(() => useUpdateSale(SALE_ID), { wrapper });
    await result.current.mutateAsync({ buyer_id: "b1", price_per_sack: 5_800 });
    await waitFor(() => expect(stale(client)).toBe(true));
    expect(client.getQueryState(PRODUCTION_KEY)?.isInvalidated).toBe(false);
  });

  it("is refreshed by a fixation", async () => {
    server.use(http.post("/fixations", ({ response }) => response(201).json({ data: aFixation() })));
    const { client, wrapper } = seeded();
    const { result } = renderHook(() => useRegisterFixation(), { wrapper });
    await result.current.mutateAsync({
      contract_id: SALE_CONTRACT_ID,
      quantity: sacks(1_000),
      price_per_sack: 6_000,
      fixed_on: "2026-03-10",
    });
    await waitFor(() => expect(stale(client)).toBe(true));
  });
});
