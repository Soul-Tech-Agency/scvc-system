import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import { HttpResponse, http as rawHttp } from "msw";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { SCALE_ID, TICKET_ID, aScale, aScaleRemoval, aTicket } from "../test/factories";
import { autoReversalOf, useSetScaleAutoReversal } from "./auto-reversal";
import { scaleKeys, scaleReviewKeys, ticketKeys } from "./keys";
import {
  isHeldAtScale,
  useKeepScaleRemoval,
  useRevertScaleRemoval,
  useScaleReviewSummary,
  useSetScaleRemovalReason,
} from "./scale-removals";

function wrapper() {
  const queryClient = createTestQueryClient();
  function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  }
  return { queryClient, Wrapper };
}

describe("scale removals api", () => {
  it("reads the summary", async () => {
    server.use(
      http.get("/scale-reviews/summary", ({ response }) =>
        response(200).json({ data: { removals: 3, changes: 0, reasons_pending: 2, months_closed: 0, can_decide: true } }),
      ),
    );
    const { Wrapper } = wrapper();
    const { result } = renderHook(() => useScaleReviewSummary(), { wrapper: Wrapper });
    await waitFor(() => expect(result.current.data?.removals).toBe(3));
  });

  it("sends the note only with Outro and refreshes the lists, counts and the summary", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.put("/tickets/{id}/scale-removal/reason", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aTicket({ scale_removal: aScaleRemoval({ reason: "other" }) }) });
      }),
    );
    const { Wrapper, queryClient } = wrapper();
    queryClient.setQueryData(scaleReviewKeys.summary(), { removals: 1, changes: 0, reasons_pending: 1, months_closed: 0, can_decide: true });
    queryClient.setQueryData(ticketKeys.list({ page: 1 }), { data: [], meta: { page: 1, per_page: 20, total: 0 } });
    const { result } = renderHook(() => useSetScaleRemovalReason(), { wrapper: Wrapper });

    await result.current.mutateAsync({ id: TICKET_ID, input: { reason: "other", note: "Explicação longa" } });
    await result.current.mutateAsync({ id: TICKET_ID, input: { reason: "test", note: "ignorada" } });

    expect(bodies).toEqual([{ reason: "other", note: "Explicação longa" }, { reason: "test" }]);
    expect(queryClient.getQueryState(scaleReviewKeys.summary())?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(ticketKeys.list({ page: 1 }))?.isInvalidated).toBe(true);
    expect(queryClient.getQueryData(ticketKeys.detail(TICKET_ID))).toMatchObject({ scale_removal: { reason: "other" } });
  });

  it("keeps and reverts with or without a reason body", async () => {
    const calls: string[] = [];
    server.use(
      http.post("/tickets/{id}/scale-removal/keep", async ({ request, response }) => {
        calls.push(`keep ${JSON.stringify(await request.json())}`);
        return response(200).json({ data: aTicket({ scale_removal: aScaleRemoval({ status: "kept" }) }) });
      }),
      http.post("/tickets/{id}/scale-removal/revert", async ({ request, response }) => {
        calls.push(`revert ${JSON.stringify(await request.json())}`);
        return response(200).json({ data: aTicket({ scale_removal: aScaleRemoval({ status: "reverting" }) }) });
      }),
    );
    const { Wrapper } = wrapper();
    const keep = renderHook(() => useKeepScaleRemoval(), { wrapper: Wrapper });
    const revert = renderHook(() => useRevertScaleRemoval(), { wrapper: Wrapper });

    await keep.result.current.mutateAsync({ id: TICKET_ID });
    await revert.result.current.mutateAsync({ id: TICKET_ID, input: { reason: "duplicate" } });
    expect(calls).toEqual(["keep {}", 'revert {"reason":"duplicate"}']);
  });

  it("switches the automatic reversal and stores the scale", async () => {
    const bodies: unknown[] = [];
    server.use(
      rawHttp.put(`${API_URL}/scales/:id/auto-reversal`, async ({ request }) => {
        bodies.push(await request.json());
        return HttpResponse.json({
          data: {
            ...aScale(),
            auto_reversal: {
              enabled: true,
              since: "2026-12-03T13:55:00Z",
              enabled_by_user_id: null,
              enabled_by_name: null,
              daily_cap: 3,
              used_last_24h: 0,
            },
          },
        });
      }),
    );
    const { Wrapper, queryClient } = wrapper();
    const { result } = renderHook(() => useSetScaleAutoReversal(SCALE_ID), { wrapper: Wrapper });
    await result.current.mutateAsync(true);

    expect(bodies).toEqual([{ enabled: true }]);
    const stored = queryClient.getQueryData<ReturnType<typeof aScale>>(scaleKeys.detail(SCALE_ID));
    expect(stored && autoReversalOf(stored)?.enabled).toBe(true);
  });

  it("tells when a ticket is held at the scale", () => {
    expect(isHeldAtScale(aTicket())).toBe(false);
    expect(isHeldAtScale(aTicket({ scale_removal: aScaleRemoval({ status: "excluded" }) }))).toBe(true);
    expect(isHeldAtScale(aTicket({ scale_removal: aScaleRemoval({ status: "kept" }) }))).toBe(false);
  });
});
