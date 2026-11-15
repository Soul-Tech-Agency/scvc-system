import { QueryClientProvider, type QueryClient } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { accountKeys } from "@/lib/account/keys";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { aBuildingExport, aReadyExport, anExpiredExport, EXPORTS_NOW, exportsPage } from "../test/factories";
import {
  canDownload,
  companyExportDownloadPath,
  companyExportKeys,
  fetchCompanyExports,
  useCompanyExports,
  type CompanyExportsPage,
} from "./company-exports";

function serveExports(pages: CompanyExportsPage[]) {
  const queries: URLSearchParams[] = [];
  server.use(
    http.get("/company-exports", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams);
      const body = pages[Math.min(queries.length - 1, pages.length - 1)];
      return response(200).json(body);
    }),
  );
  return queries;
}

function wrapperFor(queryClient: QueryClient) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  };
}

afterEach(() => {
  vi.useRealTimers();
});

describe("data_export company exports api", () => {
  it("asks for the user's exports, 100 per page", async () => {
    const queries = serveExports([exportsPage([aReadyExport()])]);

    await expect(fetchCompanyExports(2)).resolves.toMatchObject({ data: [{ status: "ready" }] });
    expect(queries[0].get("page")).toBe("2");
    expect(queries[0].get("per_page")).toBe("100");
  });

  it("turns an API error into its message", async () => {
    server.use(
      http.get("/company-exports", ({ response }) =>
        response(400).json(errorBody("bad_request", "Parâmetros inválidos.")),
      ),
    );

    await expect(fetchCompanyExports(1)).rejects.toMatchObject({ status: 400, message: "Parâmetros inválidos." });
  });

  it("keeps the list under the account's export key and refreshes the shell's entry", async () => {
    serveExports([exportsPage([anExpiredExport(), aReadyExport()])]);
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(accountKeys.companyExportsPresence(), false);

    const { result } = renderHook(() => useCompanyExports(), { wrapper: wrapperFor(queryClient) });

    await waitFor(() => expect(result.current.query.isSuccess).toBe(true));
    expect(companyExportKeys.page(1).slice(0, 2)).toEqual([...accountKeys.companyExports()]);
    expect(queryClient.getQueryData(companyExportKeys.page(1))).toMatchObject({ meta: { total: 2 } });
    expect(queryClient.getQueryData(accountKeys.companyExportsPresence())).toBe(true);
  });

  it("hides the shell's entry when no export is building or ready", async () => {
    serveExports([exportsPage([anExpiredExport()])]);
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(accountKeys.companyExportsPresence(), true);

    const { result } = renderHook(() => useCompanyExports(), { wrapper: wrapperFor(queryClient) });

    await waitFor(() => expect(result.current.query.isSuccess).toBe(true));
    expect(queryClient.getQueryData(accountKeys.companyExportsPresence())).toBe(false);
  });

  it("asks the shell's entry again from a later page instead of guessing it", async () => {
    serveExports([exportsPage([anExpiredExport()], { page: 2, total: 101 })]);
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(accountKeys.companyExportsPresence(), true);

    const { result } = renderHook(() => useCompanyExports(2), { wrapper: wrapperFor(queryClient) });

    await waitFor(() => expect(result.current.query.isSuccess).toBe(true));
    const presence = queryClient.getQueryState(accountKeys.companyExportsPresence());
    expect(presence?.data).toBe(true);
    expect(presence?.isInvalidated).toBe(true);
  });

  it("refetches when the account's exports are invalidated", async () => {
    const queries = serveExports([exportsPage([aReadyExport()])]);
    const queryClient = createTestQueryClient();
    const { result } = renderHook(() => useCompanyExports(), { wrapper: wrapperFor(queryClient) });
    await waitFor(() => expect(result.current.query.isSuccess).toBe(true));

    await queryClient.invalidateQueries({ queryKey: companyExportKeys.all() });

    await waitFor(() => expect(queries).toHaveLength(2));
  });

  it("asks again every 15 seconds while a file is being built, and stops once it is ready", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true, now: EXPORTS_NOW });
    const queries = serveExports([
      exportsPage([aBuildingExport()]),
      exportsPage([aBuildingExport()]),
      exportsPage([aReadyExport({ id: aBuildingExport().id, company_name: "Fazenda Santa Luzia" })]),
    ]);
    const queryClient = createTestQueryClient();
    const { result } = renderHook(() => useCompanyExports(), { wrapper: wrapperFor(queryClient) });
    await waitFor(() => expect(result.current.query.data?.data[0].status).toBe("building"));
    expect(queries).toHaveLength(1);

    await vi.advanceTimersByTimeAsync(14_000);
    expect(queries).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1_500);
    await waitFor(() => expect(queries).toHaveLength(2));
    await vi.advanceTimersByTimeAsync(15_500);
    await waitFor(() => expect(result.current.query.data?.data[0].status).toBe("ready"));

    await vi.advanceTimersByTimeAsync(60_000);
    expect(queries).toHaveLength(3);
    expect(result.current.timedOut).toBe(false);
  });

  it("does not poll when nothing is being built", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true, now: EXPORTS_NOW });
    const queries = serveExports([exportsPage([aReadyExport(), anExpiredExport()])]);
    const queryClient = createTestQueryClient();
    const { result } = renderHook(() => useCompanyExports(), { wrapper: wrapperFor(queryClient) });
    await waitFor(() => expect(result.current.query.isSuccess).toBe(true));

    await vi.advanceTimersByTimeAsync(60_000);

    expect(queries).toHaveLength(1);
  });

  it("offers the download only for a ready file whose 30 days have not passed", () => {
    const now = Date.parse("2026-10-16T15:00:00Z");

    expect(canDownload(aReadyExport(), now)).toBe(true);
    expect(canDownload(aReadyExport({ expires_at: "2026-10-16T15:00:00Z" }), now)).toBe(false);
    expect(canDownload(aReadyExport({ expires_at: null }), now)).toBe(false);
    expect(canDownload(aBuildingExport(), now)).toBe(false);
    expect(canDownload(anExpiredExport(), now)).toBe(false);
  });

  it("builds the download path of an export", () => {
    expect(companyExportDownloadPath("e1")).toBe("/company-exports/e1/download");
  });
});
