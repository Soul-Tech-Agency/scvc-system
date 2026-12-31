import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { errorBody } from "@/test/factories";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { TICKET_ID, aTicket } from "../test/factories";
import { serveTickets } from "../test/helpers";
import { NEW_ID, REDO_ID, aB3Ticket, aScaleChange, aScaleRedo, b3Http } from "../test/scale-b3";
import { scaleReviewKeys, ticketKeys } from "./keys";
import {
  candidatesOf,
  changeOf,
  correctionsOf,
  isChangeInReview,
  redosOf,
  sourceOf,
  useApplyScaleChange,
  useDeclineScaleChange,
  useRedoTargets,
  useRejectScaleRedo,
} from "./scale-changes";
import { useKeepScaleRemoval, useSetScaleRemovalReason } from "./scale-removals";

function wrapper() {
  const queryClient = createTestQueryClient();
  function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  }
  return { queryClient, Wrapper };
}

describe("scale changes api", () => {
  it("reads the B3 fields of a ticket, leaving rejected pairs out", () => {
    const ticket = aB3Ticket({
      scale_change: aScaleChange(),
      scale_redos: [aScaleRedo(), aScaleRedo({ id: "x", status: "rejected" })],
      scale_redo_candidates: [{ ticket_id: NEW_ID, scale_code: "48214", difference_kg: "10" }],
    });
    expect(isChangeInReview(ticket)).toBe(true);
    expect(changeOf(ticket)?.reasons).toEqual(["producer_change"]);
    expect(redosOf(ticket).map((redo) => redo.id)).toEqual([REDO_ID]);
    expect(candidatesOf(ticket)).toHaveLength(1);
    expect(changeOf(aTicket())).toBeNull();
    expect(redosOf(aTicket())).toEqual([]);
    const old = correctionsOf(
      aTicket({ corrections: [{ corrected_at: "2026-12-01T10:00:00Z", fields: ["tractor_plate"], reason: "x", user_id: null, user_name: null }] }),
    );
    expect(old[0] && sourceOf(old[0])).toBe("scale");
  });

  it("applies and declines a change and refreshes the ticket, lists and summary", async () => {
    const calls: string[] = [];
    server.use(
      b3Http.post("/tickets/{id}/scale-change/apply", async ({ params, request, response }) => {
        calls.push(`apply ${params.id} ${JSON.stringify(await request.json())}`);
        return response(200).json({ data: aTicket() });
      }),
      b3Http.post("/tickets/{id}/scale-change/decline", async ({ params, request, response }) => {
        calls.push(`decline ${params.id} ${JSON.stringify(await request.json())}`);
        return response(200).json({ data: aTicket() });
      }),
    );
    const { Wrapper, queryClient } = wrapper();
    queryClient.setQueryData(scaleReviewKeys.summary(), { removals: 0, changes: 1, reasons_pending: 0, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0, can_decide: true });
    queryClient.setQueryData(ticketKeys.list({ page: 1 }), { data: [], meta: { page: 1, per_page: 20, total: 0 } });
    const apply = renderHook(() => useApplyScaleChange(), { wrapper: Wrapper });
    const decline = renderHook(() => useDeclineScaleChange(), { wrapper: Wrapper });

    await apply.result.current.mutateAsync({ id: TICKET_ID, reason: "Conferido" });
    await decline.result.current.mutateAsync({ id: TICKET_ID, reason: "Conferido" });

    expect(calls).toEqual([`apply ${TICKET_ID} {"reason":"Conferido"}`, `decline ${TICKET_ID} {"reason":"Conferido"}`]);
    expect(queryClient.getQueryState(scaleReviewKeys.summary())?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(ticketKeys.list({ page: 1 }))?.isInvalidated).toBe(true);
    expect(queryClient.getQueryData(ticketKeys.detail(TICKET_ID))).toBeDefined();
  });

  it("rejects a pair and surfaces scale_redo_not_open", async () => {
    let first = true;
    server.use(
      b3Http.post("/scale-redos/{id}/reject", ({ response }) => {
        if (first) {
          first = false;
          return response(200).json({ data: aTicket() });
        }
        return response(422).json(errorBody("scale_redo_not_open", "Esta ligação já foi desfeita."));
      }),
    );
    const { Wrapper } = wrapper();
    const { result } = renderHook(() => useRejectScaleRedo(), { wrapper: Wrapper });
    await result.current.mutateAsync(REDO_ID);
    await expect(result.current.mutateAsync(REDO_ID)).rejects.toMatchObject({ code: "scale_redo_not_open" });
  });

  it("sends redo_ticket_id only with Peso errado on the reason and the decisions", async () => {
    const bodies: unknown[] = [];
    server.use(
      b3Http.put("/tickets/{id}/scale-removal/reason", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aTicket() });
      }),
      b3Http.post("/tickets/{id}/scale-removal/keep", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aTicket() });
      }),
    );
    const { Wrapper } = wrapper();
    const reason = renderHook(() => useSetScaleRemovalReason(), { wrapper: Wrapper });
    const keep = renderHook(() => useKeepScaleRemoval(), { wrapper: Wrapper });

    await reason.result.current.mutateAsync({ id: TICKET_ID, input: { reason: "wrong_weight_redone", redo_ticket_id: NEW_ID } });
    await reason.result.current.mutateAsync({ id: TICKET_ID, input: { reason: "duplicate", redo_ticket_id: NEW_ID } });
    await keep.result.current.mutateAsync({ id: TICKET_ID, input: { reason: "wrong_weight_redone", redo_ticket_id: NEW_ID } });

    expect(bodies).toEqual([
      { reason: "wrong_weight_redone", redo_ticket_id: NEW_ID },
      { reason: "duplicate" },
      { reason: "wrong_weight_redone", redo_ticket_id: NEW_ID },
    ]);
  });

  it("searches the new ticket among the scale's redo targets only after typing", async () => {
    const served = serveTickets(() => [aTicket({ id: NEW_ID, scale_code: "48214" })]);
    const { Wrapper } = wrapper();
    const { result, rerender } = renderHook(({ search }) => useRedoTargets("s1", search, true), {
      wrapper: Wrapper,
      initialProps: { search: "" },
    });
    expect(result.current.fetchStatus).toBe("idle");
    rerender({ search: "482" });
    await waitFor(() => expect(result.current.data?.data).toHaveLength(1));
    const query = served.queries.at(-1);
    expect(query?.get("scale_id")).toBe("s1");
    expect(query?.get("search")).toBe("482");
    expect(query?.get("scale_redo_target")).toBe("true");
    expect(query?.get("per_page")).toBe("10");
  });
});
