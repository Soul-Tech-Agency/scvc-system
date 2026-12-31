import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { delay } from "msw";
import { describe, expect, it } from "vitest";

import { ApiError } from "@/lib/api/api-error";
import { CHANGED_MONTHS_KEY } from "@/lib/records/changed-months";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import {
  ACCOUNT_ID,
  MONTH,
  aMatchedReconciliation,
  aMonthDetail,
  aMonthSummary,
  aCloseSettingsAccount,
  aReconciliation,
  sampleOfxFile,
} from "../test/factories";
import { apiError, failWith, closeHttp, serveMonths, serveUpload } from "../test/serve";
import { periodCloseKeys } from "./keys";
import {
  fetchCloseMonths,
  useCloseAccount,
  useCloseMonth,
  useCloseMonthAction,
  useCloseMonths,
  useCreateMatch,
  useReconciliation,
  useReopenAccount,
  useReopenMonth,
  useSaveCloseSettings,
  useUploadStatement,
  fetchCloseProgress,
} from "./period-close";

function wrapperWith(queryClient = createTestQueryClient()) {
  function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  }
  return { queryClient, wrapper: Wrapper };
}

describe("period close reads", () => {
  it("reads the months of a year", async () => {
    const served = serveMonths(() => [aMonthSummary()]);
    const { wrapper } = wrapperWith();
    const { result } = renderHook(() => useCloseMonths(2026), { wrapper });
    await waitFor(() => expect(result.current.data).toEqual([aMonthSummary()]));
    expect(served.queries[0]?.get("year")).toBe("2026");
  });

  it("reads a month and an account's reconciliation", async () => {
    server.use(
      closeHttp.get("/period-closes/months/{month}", ({ params, response }) =>
        response(200).json({ data: aMonthDetail({ month: String(params.month) }) }),
      ),
      closeHttp.get("/accounts/{id}/reconciliations/{month}", ({ params, response }) =>
        response(200).json({ data: aReconciliation({ month: String(params.month) }) }),
      ),
    );
    const { wrapper } = wrapperWith();
    const month = renderHook(() => useCloseMonth(MONTH), { wrapper });
    const reconciliation = renderHook(() => useReconciliation(ACCOUNT_ID, MONTH), { wrapper });
    await waitFor(() => expect(month.result.current.data?.month).toBe(MONTH));
    await waitFor(() => expect(reconciliation.result.current.data?.account.id).toBe(ACCOUNT_ID));
  });

  it("turns a refusal into an ApiError with the API's message", async () => {
    failWith("get", "/period-closes/months", 403, apiError("forbidden", "Você não tem permissão para esta ação."));
    await expect(fetchCloseMonths(2026)).rejects.toBeInstanceOf(ApiError);
  });

  it("walks back year by year to the last closed month, past two years (m7)", async () => {
    const served = serveMonths((year) => {
      if (year === 2023) return [aMonthSummary({ month: "2023-05", state: "closed" })];
      if (year < 2020) return [];
      return [aMonthSummary({ month: `${year}-01` })];
    });
    await expect(fetchCloseProgress(2026)).resolves.toEqual({ lastClosed: "2023-05", nextToClose: "2023-06" });
    expect(served.queries.map((query) => query.get("year"))).toEqual(["2026", "2025", "2024", "2023"]);
  });

  it("takes the first close month as the next to close when none is closed", async () => {
    serveMonths((year) => (year >= 2025 ? [aMonthSummary({ month: `${year}-12` }), aMonthSummary({ month: `${year}-02` })] : []));
    await expect(fetchCloseProgress(2026)).resolves.toEqual({ lastClosed: null, nextToClose: "2025-02" });
  });

  it("stops at a year with no months", async () => {
    serveMonths(() => []);
    await expect(fetchCloseProgress(2026)).resolves.toEqual({ lastClosed: null, nextToClose: null });
  });
});

describe("period close writes", () => {
  it("matches and puts the answer in the cache, then reads the month again", async () => {
    let body: unknown = null;
    let monthReads = 0;
    server.use(
      closeHttp.post("/accounts/{id}/reconciliations/{month}/matches", async ({ request, response }) => {
        body = await request.json();
        return response(201).json({ data: aMatchedReconciliation() });
      }),
      closeHttp.get("/period-closes/months/{month}", ({ response }) => {
        monthReads += 1;
        return response(200).json({ data: aMonthDetail() });
      }),
    );
    const { wrapper, queryClient } = wrapperWith();
    const month = renderHook(() => useCloseMonth(MONTH), { wrapper });
    await waitFor(() => expect(monthReads).toBe(1));
    const { result } = renderHook(() => useCreateMatch(), { wrapper });
    await act(() =>
      result.current.mutateAsync({ accountId: ACCOUNT_ID, month: MONTH, lineIds: ["l1"], transactionIds: ["t1", "t2"] }),
    );
    expect(body).toEqual({ line_ids: ["l1"], transaction_ids: ["t1", "t2"] });
    expect(queryClient.getQueryData(periodCloseKeys.reconciliation(ACCOUNT_ID, MONTH))).toEqual(aMatchedReconciliation());
    await waitFor(() => expect(monthReads).toBe(2));
    month.unmount();
  });

  it("uploads the OFX as multipart and keeps the counts for the page", async () => {
    let fileName: string | null = null;
    serveUpload((form) => {
      const file = form.get("file");
      fileName = file !== null && typeof file !== "string" ? file.name : null;
      return {
        status: 201,
        body: { data: aReconciliation(), replaced: false, lines_read: 1, auto_matched: 0, duplicates: 0, dropped_matches: [] },
      };
    });
    const { wrapper, queryClient } = wrapperWith();
    const { result } = renderHook(() => useUploadStatement(), { wrapper });
    await act(() => result.current.mutateAsync({ accountId: ACCOUNT_ID, month: MONTH, file: sampleOfxFile() }));
    expect(fileName).toBe("extrato.ofx");
    expect(queryClient.getQueryData(periodCloseKeys.uploadOutcome(ACCOUNT_ID, MONTH))).toBeUndefined();
    expect(queryClient.getQueryData(periodCloseKeys.reconciliation(ACCOUNT_ID, MONTH))).toEqual(aReconciliation());
  });

  it("closing the month marks the last closed month stale (m4)", async () => {
    server.use(
      closeHttp.post("/period-closes/months/{month}/close", ({ response }) =>
        response(200).json({ data: aMonthDetail({ state: "closed" }) }),
      ),
    );
    const { wrapper, queryClient } = wrapperWith();
    queryClient.setQueryData(periodCloseKeys.lastClosed(2026), { lastClosed: null, nextToClose: MONTH });
    const { result } = renderHook(() => useCloseMonthAction(), { wrapper });
    await act(() => result.current.mutateAsync(MONTH));
    expect(queryClient.getQueryState(periodCloseKeys.lastClosed(2026))?.isInvalidated).toBe(true);
  });

  it("reopening the month or an account marks the bell's changed months stale", async () => {
    const reason = "Nota atrasada de julho.";
    server.use(
      closeHttp.post("/period-closes/months/{month}/reopen", ({ response }) =>
        response(200).json({ data: aMonthDetail({ state: "reopened" }) }),
      ),
      closeHttp.post("/accounts/{id}/period-closes/{month}/reopen", ({ response }) =>
        response(200).json({ data: { account_months: [MONTH], company_months: [MONTH] } }),
      ),
    );
    const { wrapper, queryClient } = wrapperWith();
    const { result } = renderHook(() => ({ month: useReopenMonth(), account: useReopenAccount() }), { wrapper });
    const isStale = () => queryClient.getQueryState(CHANGED_MONTHS_KEY)?.isInvalidated;

    queryClient.setQueryData(CHANGED_MONTHS_KEY, { data: [] });
    await act(() => result.current.month.mutateAsync({ month: MONTH, reason }));
    expect(isStale()).toBe(true);

    queryClient.setQueryData(CHANGED_MONTHS_KEY, { data: [] });
    expect(isStale()).toBe(false);
    await act(() => result.current.account.mutateAsync({ accountId: ACCOUNT_ID, month: MONTH, reason }));
    expect(isStale()).toBe(true);
  });

  it("closes, reopens with a reason and saves the settings with the version", async () => {
    const bodies: unknown[] = [];
    server.use(
      closeHttp.post("/accounts/{id}/period-closes", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({
          data: {
            id: "c1",
            account_id: ACCOUNT_ID,
            month: MONTH,
            closed_at: "2026-08-04T12:00:00Z",
            closed_by_name: "Magno",
            system_balance_cents: 43700,
            compared_balance_cents: 43700,
            compared_source: "ledger",
            month_closed: false,
          },
        });
      }),
      closeHttp.post("/accounts/{id}/period-closes/{month}/reopen", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { account_months: [MONTH], company_months: [] } });
      }),
      closeHttp.patch("/accounts/{id}/close-settings", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({
          data: aCloseSettingsAccount({ statement_mode: "with_statement", first_close_month: "2026-06", close_settings_version: 2 }),
        });
      }),
    );
    const { wrapper } = wrapperWith();
    const close = renderHook(() => useCloseAccount(), { wrapper });
    const reopen = renderHook(() => useReopenAccount(), { wrapper });
    const settings = renderHook(() => useSaveCloseSettings(), { wrapper });
    await act(() => close.result.current.mutateAsync({ accountId: ACCOUNT_ID, month: MONTH, counted_balance_cents: 100 }));
    await act(() => reopen.result.current.mutateAsync({ accountId: ACCOUNT_ID, month: MONTH, reason: "Nota atrasada de julho." }));
    await act(() =>
      settings.result.current.mutateAsync({
        accountId: ACCOUNT_ID,
        statement_mode: "with_statement",
        first_close_month: "2026-06",
        version: 1,
      }),
    );
    expect(bodies).toEqual([
      { month: MONTH, counted_balance_cents: 100 },
      { reason: "Nota atrasada de julho." },
      { statement_mode: "with_statement", first_close_month: "2026-06", version: 1 },
    ]);
  });
});

describe("month writes and reads in flight", () => {
  it("keeps the close's answer when an older read of the month was still in flight", async () => {
    let reads = 0;
    server.use(
      closeHttp.get("/period-closes/months/{month}", async ({ response }) => {
        reads += 1;
        if (reads > 1) await delay(300);
        return response(200).json({ data: aMonthDetail({ state: "reopened" }) });
      }),
      closeHttp.post("/period-closes/months/{month}/close", ({ response }) =>
        response(200).json({ data: aMonthDetail({ state: "closed" }) }),
      ),
    );
    const { wrapper, queryClient } = wrapperWith();
    const month = renderHook(() => useCloseMonth(MONTH), { wrapper });
    await waitFor(() => expect(month.result.current.data?.state).toBe("reopened"));
    void queryClient.refetchQueries({ queryKey: periodCloseKeys.month(MONTH) });
    await waitFor(() => expect(reads).toBe(2));
    const close = renderHook(() => useCloseMonthAction(), { wrapper });
    await act(() => close.result.current.mutateAsync(MONTH));
    await delay(400);
    expect(queryClient.getQueryData<{ state: string }>(periodCloseKeys.month(MONTH))?.state).toBe("closed");
    month.unmount();
  });
});
