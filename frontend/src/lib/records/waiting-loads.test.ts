import { afterEach, describe, expect, it, vi } from "vitest";

import { createTestQueryClient } from "@/test/render";

import { WAITING_LOADS_KEY, refreshWaitingLoads } from "./waiting-loads";

describe("refreshWaitingLoads", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("reads at once, and again after the time the stock and the finance take", () => {
    vi.useFakeTimers();
    const queryClient = createTestQueryClient();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");

    refreshWaitingLoads(queryClient);
    expect(invalidate.mock.calls).toEqual([[{ queryKey: WAITING_LOADS_KEY }]]);

    vi.advanceTimersByTime(3_000);
    expect(invalidate.mock.calls).toEqual([[{ queryKey: WAITING_LOADS_KEY }], [{ queryKey: WAITING_LOADS_KEY }]]);
  });
});
