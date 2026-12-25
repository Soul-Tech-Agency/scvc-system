import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { accountKeys, companyKeys } from "@/lib/account/keys";
import type { CompanyPurgeRequest } from "@/lib/records/company-purge";
import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { useRemoveCompany } from "./companies";
import {
  confirmCompanyPurge,
  fetchRemovedCompanies,
  findRemovedCompany,
  readCompanyPurge,
  removedCompanyKeys,
  requestCompanyPurge,
  useRemovedCompanies,
  useRequestCompanyPurge,
} from "./company-purge";

const SCHEDULED = {
  status: "scheduled" as const,
  purge_at: "2026-10-16T17:30:00Z",
  requested_by: "01960000-0000-7000-8000-000000000001",
  requested_by_name: "Lauro Tavares",
};

function aRequest(overrides: Partial<CompanyPurgeRequest> = {}): CompanyPurgeRequest {
  return {
    id: "p1",
    company_id: "c1",
    requested_by: "u1",
    channel: "whatsapp",
    status: "awaiting_code",
    purge_at: null,
    canceled_by: null,
    created_at: "2026-10-15T17:30:00Z",
    ...overrides,
  };
}

function wrapperWith(queryClient = createTestQueryClient()) {
  function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  }
  return { queryClient, wrapper: Wrapper };
}

describe("company purge api", () => {
  it("asks the purge of the active company with its header and the channel", async () => {
    const seen: unknown[] = [];
    server.use(
      http.post("/company/purge", async ({ request, response }) => {
        seen.push(request.headers.get("X-Company-Id"), await request.json());
        return response(202).json({ data: aRequest() });
      }),
    );

    await expect(
      requestCompanyPurge({ kind: "active", companyId: "c1" }, "whatsapp"),
    ).resolves.toMatchObject({ id: "p1", status: "awaiting_code" });
    expect(seen).toEqual(["c1", { channel: "whatsapp" }]);
  });

  it("asks the purge of a removed company by its id", async () => {
    const seen: unknown[] = [];
    server.use(
      http.post("/companies/{id}/purge", async ({ params, request, response }) => {
        seen.push(params.id, await request.json());
        return response(202).json({ data: aRequest({ channel: "email" }) });
      }),
    );

    await requestCompanyPurge({ kind: "removed", companyId: "c9" }, "email");

    expect(seen).toEqual(["c9", { channel: "email" }]);
  });

  it("confirms the code with only the request id and the code", async () => {
    let sent: unknown = null;
    server.use(
      http.post("/auth/company-purge-confirmations", async ({ request, response }) => {
        sent = await request.json();
        return response(200).json({ data: { purge_request_id: "p1" } });
      }),
    );

    await expect(confirmCompanyPurge({ purge_request_id: "p1", code: "012345" })).resolves.toEqual({
      purge_request_id: "p1",
    });
    expect(sent).toEqual({ purge_request_id: "p1", code: "012345" });
  });

  it("keeps a 429 too_many_attempts as an ApiError of its own code", async () => {
    server.use(
      http.post("/auth/company-purge-confirmations", ({ response }) =>
        response(429).json(
          errorBody("too_many_attempts", "Muitas tentativas. Tente de novo mais tarde."),
        ),
      ),
    );

    await expect(confirmCompanyPurge({ purge_request_id: "p1", code: "012345" })).rejects.toMatchObject({
      status: 429,
      code: "too_many_attempts",
    });
  });

  it("lists the removed companies with removed=true, 100 per page", async () => {
    let query = "";
    server.use(
      http.get("/companies", ({ request, response }) => {
        query = new URL(request.url).search;
        return response(200).json({ data: [], meta: { page: 2, per_page: 100, total: 0 } });
      }),
    );

    await fetchRemovedCompanies(2);

    expect(new URLSearchParams(query).get("removed")).toBe("true");
    expect(new URLSearchParams(query).get("page")).toBe("2");
    expect(new URLSearchParams(query).get("per_page")).toBe("100");
  });

  it("keeps the list under the account's removed companies and refreshes the shell's entry", async () => {
    server.use(
      http.get("/companies", ({ response }) =>
        response(200).json({ data: [aCompany()], meta: { page: 1, per_page: 100, total: 1 } }),
      ),
    );
    const { queryClient, wrapper } = wrapperWith();

    const { result } = renderHook(() => useRemovedCompanies(1), { wrapper });

    await waitFor(() => expect(result.current.data?.meta.total).toBe(1));
    expect(removedCompanyKeys.page(1).slice(0, 2)).toEqual([...accountKeys.removedCompanies()]);
    expect(queryClient.getQueryData(accountKeys.removedCompaniesPresence())).toBe(true);
  });

  it("refreshes the removed companies after asking for a purge", async () => {
    server.use(
      http.post("/company/purge", ({ response }) => response(202).json({ data: aRequest() })),
    );
    const { queryClient, wrapper } = wrapperWith();
    queryClient.setQueryData(removedCompanyKeys.page(1), { data: [], meta: { page: 1, per_page: 100, total: 0 } });
    queryClient.setQueryData(accountKeys.removedCompaniesPresence(), false);

    const { result } = renderHook(
      () => useRequestCompanyPurge({ kind: "active", companyId: "c1" }),
      { wrapper },
    );
    await result.current.mutateAsync("whatsapp");

    await waitFor(() => {
      expect(queryClient.getQueryState(removedCompanyKeys.page(1))?.isInvalidated).toBe(true);
      expect(queryClient.getQueryState(accountKeys.removedCompaniesPresence())?.isInvalidated).toBe(true);
    });
  });

  it("refreshes the removed companies after removing a company", async () => {
    server.use(http.delete("/company", ({ response }) => response(200).json({ data: aCompany() })));
    const { queryClient, wrapper } = wrapperWith();
    queryClient.setQueryData(accountKeys.removedCompaniesPresence(), false);

    const { result } = renderHook(() => useRemoveCompany("c1"), { wrapper });
    await result.current.mutateAsync();

    await waitFor(() =>
      expect(queryClient.getQueryState(accountKeys.removedCompaniesPresence())?.isInvalidated).toBe(true),
    );
  });

  it("reads the purge of the active company and of a removed one, fresh", async () => {
    server.use(
      http.get("/company", ({ response }) =>
        response(200).json({ data: aCompany({ id: "c1", purge: SCHEDULED }) }),
      ),
      http.get("/companies", ({ response }) =>
        response(200).json({
          data: [aCompany({ id: "c9", purge: { ...SCHEDULED, status: "exporting" } })],
          meta: { page: 1, per_page: 100, total: 1 },
        }),
      ),
    );
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(companyKeys.detail("c1"), aCompany({ id: "c1" }));

    await expect(readCompanyPurge(queryClient, { kind: "active", companyId: "c1" })).resolves.toEqual(
      SCHEDULED,
    );
    await expect(
      readCompanyPurge(queryClient, { kind: "removed", companyId: "c9" }),
    ).resolves.toMatchObject({ status: "exporting" });
    await expect(readCompanyPurge(queryClient, { kind: "removed", companyId: "other" })).resolves.toBeNull();
  });
  it("pages through the removed companies to find one, and stops at the last page", async () => {
    const pages: number[] = [];
    server.use(
      http.get("/companies", ({ request, response }) => {
        const page = Number(new URL(request.url).searchParams.get("page"));
        pages.push(page);
        const data =
          page === 1
            ? Array.from({ length: 100 }, (_, index) => aCompany({ id: `other${index}` }))
            : [aCompany({ id: "c9", purge: SCHEDULED })];
        return response(200).json({ data, meta: { page, per_page: 100, total: 101 } });
      }),
    );

    await expect(findRemovedCompany("c9")).resolves.toMatchObject({ id: "c9" });
    expect(pages).toEqual([1, 2]);
    await expect(
      readCompanyPurge(createTestQueryClient(), { kind: "removed", companyId: "c9" }),
    ).resolves.toEqual(SCHEDULED);

    pages.length = 0;
    await expect(findRemovedCompany("missing")).resolves.toBeNull();
    expect(pages).toEqual([1, 2]);
  });
});
