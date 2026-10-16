import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { ActiveCompanyProvider, type ActiveCompany } from "@/lib/account/active-company-context";
import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient, restrictedTo } from "@/test/render";

import {
  aChangeRecord,
  aRequestRecord,
  aRequestRecordSummary,
  ana,
  lastQuery,
  serveActors,
  serveChangeRecord,
  serveChangeRecords,
  serveRequestRecord,
  serveRequestRecords,
} from "../test/helpers";
import { useActorLists } from "./actors";
import { fetchChangeRecords, useChangeRecord, useChangeRecords } from "./change-records";
import { changeRecordKeys, requestRecordKeys } from "./keys";
import { fetchRequestRecords, useRequestRecord, useRequestRecords } from "./request-records";

function wrapperWith(
  client = createTestQueryClient(),
  membership: ActiveCompany["membership"] = {
    member_id: "m1",
    role: "owner",
    permissions: [],
  },
) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={client}>
        <ActiveCompanyProvider value={{ company: aCompany(), membership }}>{children}</ActiveCompanyProvider>
      </QueryClientProvider>
    );
  };
}

describe("change records api", () => {
  it("sends the filters and the period with their offset", async () => {
    const served = serveChangeRecords(() => [aChangeRecord()], 21);
    const page = await fetchChangeRecords({
      page: 2,
      per_page: 20,
      from: "2026-10-09T00:00:00.000-03:00",
      to: "2026-10-15T23:59:59.999-03:00",
      actor_id: "u-ana",
      entity: "partner",
      action: "party.partner.update",
      entity_id: "p1",
      request_id: "rq1",
    });

    expect(page.meta.total).toBe(21);
    const query = lastQuery(served);
    expect(query.get("from")).toBe("2026-10-09T00:00:00.000-03:00");
    expect(query.get("to")).toBe("2026-10-15T23:59:59.999-03:00");
    expect(query.get("actor_id")).toBe("u-ana");
    expect(query.get("entity")).toBe("partner");
    expect(query.get("action")).toBe("party.partner.update");
    expect(query.get("entity_id")).toBe("p1");
    expect(query.get("request_id")).toBe("rq1");
  });

  it("lists and reads one record, keyed by the factory", async () => {
    serveChangeRecords(() => [aChangeRecord()]);
    serveChangeRecord(aChangeRecord({ id: "cr9" }));
    const client = createTestQueryClient();
    const list = renderHook(() => useChangeRecords({ page: 1 }), { wrapper: wrapperWith(client) });
    const detail = renderHook(() => useChangeRecord("cr9"), { wrapper: wrapperWith(client) });

    await waitFor(() => expect(list.result.current.data?.data).toHaveLength(1));
    await waitFor(() => expect(detail.result.current.data?.id).toBe("cr9"));
    expect(client.getQueryData(changeRecordKeys.detail("cr9"))).toMatchObject({ id: "cr9" });
    expect(client.getQueryData(changeRecordKeys.list({ page: 1 }))).toMatchObject({ meta: { total: 1 } });
  });

  it("turns a 422 on the period into an ApiError with its field", async () => {
    server.use(
      http.get("/change-records", ({ response }) =>
        response(422).json(errorBody("invalid", "A data final não pode ser antes da inicial.", "to")),
      ),
    );
    const { result } = renderHook(() => useChangeRecords({ page: 1 }), { wrapper: wrapperWith() });

    await waitFor(() => expect(result.current.isError).toBe(true));
    expect(result.current.error).toMatchObject({ status: 422, code: "invalid", field: "to" });
  });

  it("answers 404 for a record of another company", async () => {
    serveChangeRecord(null);
    const { result } = renderHook(() => useChangeRecord("x"), { wrapper: wrapperWith() });

    await waitFor(() => expect(result.current.isError).toBe(true));
    expect(result.current.error).toMatchObject({ status: 404, code: "not_found" });
  });
});

describe("request records api", () => {
  it("sends the method, the result code, and the route", async () => {
    const served = serveRequestRecords(() => [aRequestRecordSummary()]);
    await fetchRequestRecords({ page: 1, method: "DELETE", status: 403, route: "/partners/{id}" });

    const query = lastQuery(served);
    expect(query.get("method")).toBe("DELETE");
    expect(query.get("status")).toBe("403");
    expect(query.get("route")).toBe("/partners/{id}");
  });

  it("lists and reads one record", async () => {
    serveRequestRecords(() => [aRequestRecordSummary()]);
    serveRequestRecord(aRequestRecord({ id: "rr9" }));
    const client = createTestQueryClient();
    const list = renderHook(() => useRequestRecords({ page: 1 }), { wrapper: wrapperWith(client) });
    const detail = renderHook(() => useRequestRecord("rr9"), { wrapper: wrapperWith(client) });

    await waitFor(() => expect(list.result.current.data?.data).toHaveLength(1));
    await waitFor(() => expect(detail.result.current.data?.ip).toBe("177.12.0.1"));
    expect(client.getQueryData(requestRecordKeys.detail("rr9"))).toMatchObject({ id: "rr9" });
  });
});

describe("actor lists", () => {
  it("loads the members and the keys only when asked", async () => {
    const served = serveActors({ members: [ana] });
    const { result, rerender } = renderHook(({ enabled }) => useActorLists({ enabled }), {
      wrapper: wrapperWith(),
      initialProps: { enabled: false },
    });
    expect(served.queries).toHaveLength(0);

    rerender({ enabled: true });
    await waitFor(() => expect(result.current.members).toEqual([ana]));
    expect(served.queries.every((query) => query.get("per_page") === "100")).toBe(true);
  });

  it("skips the lists the member may not read", async () => {
    const served = serveActors({ members: [ana] });
    const { result } = renderHook(() => useActorLists({ enabled: true }), {
      wrapper: wrapperWith(createTestQueryClient(), restrictedTo("change_record:read")),
    });

    await waitFor(() => expect(result.current.isLoading).toBe(false));
    expect(result.current.members).toEqual([]);
    expect(served.queries).toHaveLength(0);
  });
});
