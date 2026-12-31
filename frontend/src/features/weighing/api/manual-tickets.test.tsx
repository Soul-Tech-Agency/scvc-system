import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { WAITING_LOADS_KEY } from "@/lib/records/waiting-loads";
import { createTestQueryClient } from "@/test/render";

import { aManualTicket, serveManual } from "../test/manual";
import { ticketKeys } from "./keys";
import { isManualTicket, manualOf } from "../lib/manual-ticket";
import { useDuplicateCheck, useRegisterManualTicket } from "./manual-tickets";
import { aTicket } from "../test/factories";

function wrapperWith() {
  const queryClient = createTestQueryClient();
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
  return { queryClient, wrapper };
}

describe("manual tickets API", () => {
  it("registers, caches the ticket and invalidates the lists and the waiting loads", async () => {
    const served = serveManual();
    const { queryClient, wrapper } = wrapperWith();
    queryClient.setQueryData(ticketKeys.list({}), { data: [], meta: { page: 1, per_page: 20, total: 0 } });
    queryClient.setQueryData(WAITING_LOADS_KEY, null);
    const { result } = renderHook(() => useRegisterManualTicket(), { wrapper });

    const { ticket } = await result.current.mutateAsync({
      direction: "inbound",
      product_id: "p1",
      partners: { producer: "pj" },
      own_stock: false,
      harvest_id: null,
      gross_weight_kg: 32_500,
      tare_weight_kg: 14_500,
      second_weighing_at: "2026-12-15T09:12:00-03:00",
      reason: "paper_ticket",
      weight_confirmed: false,
    });

    expect(ticket.scale_code).toBe("M-12");
    expect(served.created).toHaveLength(1);
    expect(queryClient.getQueryData(ticketKeys.detail(ticket.id))).toEqual(ticket);
    expect(queryClient.getQueryState(ticketKeys.list({}))?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(WAITING_LOADS_KEY)?.isInvalidated).toBe(true);
  });

  it("checks duplicates only when there is a body", async () => {
    const served = serveManual({ duplicates: () => ({ count: 1 }) });
    const { wrapper } = wrapperWith();
    const { result, rerender } = renderHook(
      ({ plate }: { plate: string | null }) =>
        useDuplicateCheck(
          plate ? { tractor_plate: plate, direction: "inbound", second_weighing_at: "2026-12-15T09:12:00-03:00" } : null,
        ),
      { wrapper, initialProps: { plate: null as string | null } },
    );
    expect(result.current.fetchStatus).toBe("idle");
    rerender({ plate: "ABC1D23" });
    await waitFor(() => expect(result.current.data).toEqual({ count: 1 }));
    expect(served.checks).toHaveLength(1);
  });

  it("reads the manual fields, and a scale ticket as origin Balança", () => {
    expect(isManualTicket(aManualTicket())).toBe(true);
    expect(manualOf(aManualTicket())?.source_document).toBe("8841");
    expect(isManualTicket(aTicket())).toBe(false);
    expect(isManualTicket({ ...aTicket(), origin: "scale", manual: null })).toBe(false);
  });
});
