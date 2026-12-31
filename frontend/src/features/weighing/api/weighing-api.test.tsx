import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { WAITING_LOADS_KEY } from "@/lib/records/waiting-loads";
import { aMember } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { aParticipantAlias, aScale, aTicket, TICKET_ID } from "../test/factories";
import { lastQuery, serveMembers, serveScales, serveTickets } from "../test/helpers";
import { useUpdateParticipantAlias } from "./aliases";
import { participantAliasKeys, scaleKeys, scaleReviewKeys, ticketKeys } from "./keys";
import { useEligibleResponsibles } from "./responsibles";
import { useRemoveScale, useScales } from "./scales";
import { useRevertTicket, useTicketCount, useTickets, useUpdateTicket } from "./tickets";

function wrapper() {
  const queryClient = createTestQueryClient();
  function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  }
  return { queryClient, Wrapper };
}

describe("weighing api", () => {
  it("lists the scales 100 at a time", async () => {
    const served = serveScales([aScale()]);
    const { Wrapper } = wrapper();
    const { result } = renderHook(() => useScales(), { wrapper: Wrapper });

    await waitFor(() => expect(result.current.data?.data).toHaveLength(1));
    expect(lastQuery(served).get("per_page")).toBe("100");
  });

  it("reads the tickets with the filters and a count by situation", async () => {
    const served = serveTickets(() => [aTicket()], { duplicates: 4 });
    const { Wrapper } = wrapper();
    const tickets = renderHook(() => useTickets({ page: 2, per_page: 20, stock_status: "posted" }), {
      wrapper: Wrapper,
    });
    const count = renderHook(() => useTicketCount("conferir_duplicado"), { wrapper: Wrapper });

    await waitFor(() => expect(tickets.result.current.data?.data).toHaveLength(1));
    await waitFor(() => expect(count.result.current.data).toBe(4));
    expect(lastQuery(served).get("page")).toBe("2");
    expect(lastQuery(served).get("stock_status")).toBe("posted");
  });

  it("keeps a corrected ticket and refreshes the lists, the count, and the summary", async () => {
    server.use(
      http.patch("/tickets/{id}", ({ response }) => response(200).json({ data: aTicket({ corrected: true }) })),
    );
    const { Wrapper, queryClient } = wrapper();
    queryClient.setQueryData(ticketKeys.list({ page: 1 }), { data: [], meta: { page: 1, per_page: 20, total: 0 } });
    queryClient.setQueryData(ticketKeys.count("conferir_duplicado"), 3);
    queryClient.setQueryData(scaleReviewKeys.summary(), null);
    const { result } = renderHook(() => useUpdateTicket(), { wrapper: Wrapper });

    await result.current.mutateAsync({ id: TICKET_ID, body: { reason: "Placa", tractor_plate: "AAA1A11" } });

    expect(queryClient.getQueryData<{ corrected: boolean }>(ticketKeys.detail(TICKET_ID))?.corrected).toBe(true);
    expect(queryClient.getQueryState(ticketKeys.detail(TICKET_ID))?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(ticketKeys.list({ page: 1 }))?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(ticketKeys.count("conferir_duplicado"))?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(scaleReviewKeys.summary())?.isInvalidated).toBe(true);
  });

  it("asks the stock to undo a launch, and reads the waiting loads again", async () => {
    let body: unknown = null;
    server.use(
      http.post("/tickets/{id}/revert", async ({ request, response }) => {
        body = await request.json();
        return response(200).json({ data: aTicket({ stock_status: "reversal_requested" }) });
      }),
    );
    const { Wrapper, queryClient } = wrapper();
    queryClient.setQueryData(WAITING_LOADS_KEY, null);
    const { result } = renderHook(() => useRevertTicket(), { wrapper: Wrapper });

    await result.current.mutateAsync({ id: TICKET_ID, reason: "Peso errado" });
    expect(queryClient.getQueryData<{ stock_status: string }>(ticketKeys.detail(TICKET_ID))?.stock_status).toBe(
      "reversal_requested",
    );
    expect(body).toEqual({ reason: "Peso errado" });
    expect(queryClient.getQueryState(WAITING_LOADS_KEY)?.isInvalidated).toBe(true);
  });

  it("refreshes the codes and the tickets after a link", async () => {
    server.use(
      http.patch("/participant-aliases/{id}", ({ response }) =>
        response(200).json({ data: aParticipantAlias({ partner_id: "p1", partner_name: "Magno" }) }),
      ),
    );
    const { Wrapper, queryClient } = wrapper();
    queryClient.setQueryData(participantAliasKeys.list({ page: 1 }), { data: [], meta: { page: 1, per_page: 20, total: 0 } });
    queryClient.setQueryData(ticketKeys.detail(TICKET_ID), aTicket());
    const { result } = renderHook(() => useUpdateParticipantAlias(), { wrapper: Wrapper });

    await result.current.mutateAsync({ id: "a1", body: { partner_id: "p1" } });
    expect(queryClient.getQueryState(participantAliasKeys.list({ page: 1 }))?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(ticketKeys.detail(TICKET_ID))?.isInvalidated).toBe(true);
  });

  it("refreshes the lists after a scale is removed", async () => {
    server.use(http.delete("/scales/{id}", ({ response }) => response(200).json({ data: aScale() })));
    const { Wrapper, queryClient } = wrapper();
    queryClient.setQueryData(scaleKeys.list({ page: 1 }), { data: [], meta: { page: 1, per_page: 100, total: 0 } });
    const { result } = renderHook(() => useRemoveScale(), { wrapper: Wrapper });

    await result.current.mutateAsync("s1");
    expect(queryClient.getQueryState(scaleKeys.list({ page: 1 }))?.isInvalidated).toBe(true);
  });

  it("offers as responsible only the owners and who can see the tickets", async () => {
    serveMembers([
      aMember({ id: "m1", role: "owner", permissions: [] }),
      aMember({ id: "m2", permissions: ["ticket:read"] }),
      aMember({ id: "m3", permissions: ["partner:read"] }),
    ]);
    const { Wrapper } = wrapper();
    const { result } = renderHook(() => useEligibleResponsibles(), { wrapper: Wrapper });

    await waitFor(() => expect(result.current.data?.map((member) => member.id)).toEqual(["m1", "m2"]));
  });
});
