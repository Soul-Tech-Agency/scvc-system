import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { DASHBOARD_SCOPE } from "@/lib/records/dashboard-keys";
import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { createTestQueryClient } from "@/test/render";

import { POSITION_HARVEST_ID } from "../test/employee-payments";
import { CLOSING_ID, aClosing, serveClose, serveReopen } from "../test/harvest-closings";
import { useCloseHarvest, useReopenHarvestClosing } from "./harvest-closings";

const KEYS = [
  stockBalanceKeys.list({ negative: true, exclude_closed_harvests: true, per_page: 1 }),
  [DASHBOARD_SCOPE, "c1", "values"],
];

function seeded() {
  const client = createTestQueryClient();
  for (const key of KEYS) client.setQueryData(key, {});
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  return { wrapper, stale: () => KEYS.map((key) => client.getQueryState(key)?.isInvalidated) };
}

describe("the balances and the dashboard follow the harvest's closing", () => {
  it("are read again after a closing", async () => {
    serveClose(() => aClosing());
    const { wrapper, stale } = seeded();
    const { result } = renderHook(() => useCloseHarvest(), { wrapper });
    expect(stale()).toEqual([false, false]);

    await result.current.mutateAsync({ harvest_id: POSITION_HARVEST_ID });

    expect(stale()).toEqual([true, true]);
  });

  it("are read again after a reopening", async () => {
    serveReopen(() => aClosing({ status: "reopened" }));
    const { wrapper, stale } = seeded();
    const { result } = renderHook(() => useReopenHarvestClosing(), { wrapper });

    await result.current.mutateAsync({ id: CLOSING_ID, reason: "Erro no preço" });

    expect(stale()).toEqual([true, true]);
  });
});
