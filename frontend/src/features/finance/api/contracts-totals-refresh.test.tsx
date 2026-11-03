import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { CONTRACT_ID, HARVEST_ID, SALE_CONTRACT_ID, SOY_ID, aContract, aFixation, sacks } from "../test/factories";
import { useCloseContract, useRegisterContract, useRemoveContract, useUpdateContract } from "./contracts";
import { useRegisterFixation } from "./fixations";
import { contractsTotalsKeys } from "./keys";

const PARAMS = { status: "open" } as const;
const KEY = contractsTotalsKeys.list(PARAMS);

function seeded() {
  const client = createTestQueryClient();
  client.setQueryData(KEY, { company_kind: "grain_merchant", groups: [] });
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  return { client, wrapper };
}

function stale(client: ReturnType<typeof seeded>["client"]) {
  return client.getQueryState(KEY)?.isInvalidated === true;
}

describe("the contracts totals follow the contracts", () => {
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
      if (run === "close") await result.current.close.mutateAsync(CONTRACT_ID);
      if (run === "remove") await result.current.remove.mutateAsync(CONTRACT_ID);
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
