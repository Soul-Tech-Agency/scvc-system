import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { isApiError } from "@/lib/api/api-error";
import { harvestClosingKeys } from "@/lib/records/finance-keys";
import { movementKeys } from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { createTestQueryClient } from "@/test/render";

import {
  aGrainDebt,
  aHistoryEntry,
  aSummaryRow,
  anAction,
  apiError,
  serveBoardPrice,
  serveCharge,
  serveGrainDebts,
  serveHistory,
  serveSummary,
} from "../test/grain-debts";
import {
  grainDebtKeys,
  useBoardPriceAt,
  useChargeGrainDebt,
  useGrainDebtHistory,
  useGrainDebtSummary,
  useGrainDebts,
} from "./grain-debts";

function wrapperWith(queryClient = createTestQueryClient()) {
  function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  }
  return { queryClient, wrapper: Wrapper };
}

describe("grain debt queries", () => {
  it("lists the open debts with the filters and paging as query parameters", async () => {
    const served = serveGrainDebts(() => [aGrainDebt()]);
    const { wrapper } = wrapperWith();
    const { result } = renderHook(
      () => useGrainDebts({ product_id: "p", owner_id: "o", harvest_id: "h", page: 2, per_page: 20 }),
      { wrapper },
    );
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(result.current.data?.data[0]?.owner_name).toBe("P1");
    const query = served.queries[0];
    expect(query?.get("product_id")).toBe("p");
    expect(query?.get("owner_id")).toBe("o");
    expect(query?.get("harvest_id")).toBe("h");
    expect(query?.get("page")).toBe("2");
    expect(query?.has("status")).toBe(false);
  });

  it("reads the summary rows", async () => {
    serveSummary([aSummaryRow({ system_total_quantity: -94_800_000 })]);
    const { wrapper } = wrapperWith();
    const { result } = renderHook(() => useGrainDebtSummary(), { wrapper });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(result.current.data?.[0]?.system_total_quantity).toBe(-94_800_000);
  });

  it("sends the history filters", async () => {
    const served = serveHistory(() => [aHistoryEntry()]);
    const { wrapper } = wrapperWith();
    const { result } = renderHook(
      () => useGrainDebtHistory({ action: "waived", from: "2026-12-01T00:00:00.000-03:00", owner_id: "o" }),
      { wrapper },
    );
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(served.queries[0]?.get("action")).toBe("waived");
    expect(served.queries[0]?.get("from")).toBe("2026-12-01T00:00:00.000-03:00");
    expect(served.queries[0]?.get("owner_id")).toBe("o");
  });

  it("reads the lousa in effect for the product, or null without one", async () => {
    serveBoardPrice(6_200);
    const { wrapper } = wrapperWith();
    const { result } = renderHook(() => useBoardPriceAt("milho", "2026-12-16T10:00:00.000Z"), { wrapper });
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(result.current.data?.price_per_sack).toBe(6_200);

    serveBoardPrice(null);
    const other = renderHook(() => useBoardPriceAt("soja", "2026-12-16T10:00:00.000Z"), { wrapper });
    await waitFor(() => expect(other.result.current.isSuccess).toBe(true));
    expect(other.result.current.data).toBeNull();
  });
});

describe("useChargeGrainDebt", () => {
  const body = {
    owner_id: "o",
    product_id: "p",
    harvest_id: "h",
    quantity: 6_000_000,
    price_per_sack: 6_000,
    expected_open_quantity: 18_000_000,
    due_on: "2026-12-16",
    confirmed: true as const,
  };

  it("posts the charge and refreshes the debts, the history, the balances, the movements and the closings", async () => {
    const bodies = serveCharge(() => anAction({ quantity: 6_000_000 }));
    const { queryClient, wrapper } = wrapperWith();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    const { result } = renderHook(() => useChargeGrainDebt(), { wrapper });
    let action: Awaited<ReturnType<typeof result.current.mutateAsync>> | undefined;
    await act(async () => {
      action = await result.current.mutateAsync(body);
    });
    expect(bodies).toEqual([body]);
    expect(action?.action.quantity).toBe(6_000_000);
    expect(action?.alreadySaved).toBe(false);
    const keys = invalidate.mock.calls.map(([filters]) => filters?.queryKey);
    expect(keys).toEqual(
      expect.arrayContaining([
        grainDebtKeys.lists(),
        grainDebtKeys.summary(),
        grainDebtKeys.histories(),
        stockBalanceKeys.all,
        movementKeys.all,
        harvestClosingKeys.all,
      ]),
    );
  });

  it("rejects with the API error and invalidates nothing", async () => {
    serveCharge(() => apiError(409, "grain_debt_changed", "A dívida mudou."));
    const { queryClient, wrapper } = wrapperWith();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    const { result } = renderHook(() => useChargeGrainDebt(), { wrapper });
    let caught: unknown;
    await act(async () => {
      await result.current.mutateAsync(body).catch((error: unknown) => {
        caught = error;
      });
    });
    expect(isApiError(caught) && caught.code).toBe("grain_debt_changed");
    expect(invalidate).not.toHaveBeenCalled();
  });
});
