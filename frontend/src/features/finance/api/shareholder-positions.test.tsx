import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { TITLE_ID, aTitle } from "../test/factories";
import { MILHO_ID, PARTNER_ID, aPosition, aSummary, shareholderHttp } from "../test/shareholder";
import { titleKeys } from "./keys";
import {
  shareholderKeys,
  shareholderMarkOf,
  useMarkBill,
  useSetReferencePrice,
  useShareholderPosition,
  useShareholderPositions,
  useUnmarkBill,
} from "./shareholder-positions";

function setup() {
  const queryClient = createTestQueryClient();
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
  return { queryClient, wrapper };
}

const MARK = {
  id: "m1",
  title_id: TITLE_ID,
  partner_id: PARTNER_ID,
  partner_name: null,
  marked_by_name: null,
  marked_at: "2026-12-11T14:00:00Z",
  unmarked_by_name: null,
  unmarked_at: null,
  unmark_reason: null,
};

describe("shareholder position hooks", () => {
  it("reads the list and one position under the factory keys", async () => {
    server.use(
      shareholderHttp.get("/shareholder-positions", ({ response }) => response(200).json({ data: [aSummary()] })),
      shareholderHttp.get("/shareholder-positions/{partner_id}", ({ response }) =>
        response(200).json({ data: aPosition() }),
      ),
    );
    const { queryClient, wrapper } = setup();
    const list = renderHook(() => useShareholderPositions(), { wrapper });
    const detail = renderHook(() => useShareholderPosition(PARTNER_ID), { wrapper });
    await waitFor(() => expect(list.result.current.data).toEqual([aSummary()]));
    await waitFor(() => expect(detail.result.current.data?.partner_id).toBe(PARTNER_ID));
    expect(queryClient.getQueryData(shareholderKeys.detail(PARTNER_ID))).toEqual(aPosition());
  });

  it("invalidates the positions and the conta after each write", async () => {
    server.use(
      shareholderHttp.post("/shareholder-reference-prices", ({ response }) =>
        response(201).json({
          data: { id: "r", partner_id: PARTNER_ID, product_id: MILHO_ID, price_per_sack: 1, set_by_name: null, set_at: "2026-12-11T00:00:00Z" },
        }),
      ),
      shareholderHttp.post("/shareholder-bill-marks", ({ response }) => response(201).json({ data: MARK })),
      shareholderHttp.post("/shareholder-bill-marks/{id}/unmark", ({ response }) => response(200).json({ data: MARK })),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(shareholderKeys.list(), []);
    queryClient.setQueryData(titleKeys.detail(TITLE_ID), aTitle());
    const stale = () => [
      queryClient.getQueryState(shareholderKeys.list())?.isInvalidated,
      queryClient.getQueryState(titleKeys.detail(TITLE_ID))?.isInvalidated,
    ];

    const price = renderHook(() => useSetReferencePrice(), { wrapper });
    await price.result.current.mutateAsync({ partner_id: PARTNER_ID, product_id: MILHO_ID, price_per_sack: 1 });
    expect(stale()).toEqual([true, false]);

    queryClient.setQueryData(shareholderKeys.list(), []);
    const mark = renderHook(() => useMarkBill(), { wrapper });
    await mark.result.current.mutateAsync({ title_id: TITLE_ID, partner_id: PARTNER_ID });
    expect(stale()).toEqual([true, true]);

    queryClient.setQueryData(shareholderKeys.list(), []);
    queryClient.setQueryData(titleKeys.detail(TITLE_ID), aTitle());
    const unmark = renderHook(() => useUnmarkBill(), { wrapper });
    await unmark.result.current.mutateAsync({ id: "m1", reason: "x", titleId: TITLE_ID });
    expect(stale()).toEqual([true, true]);
  });

  it("reads the mark of a conta only when the API sends one", () => {
    expect(shareholderMarkOf(aTitle())).toBeNull();
    const mark = { id: "m", partner_id: PARTNER_ID, partner_name: null, marked_at: "2026-12-11T00:00:00Z" };
    expect(shareholderMarkOf({ ...aTitle(), shareholder_mark: mark } as ReturnType<typeof aTitle>)).toEqual(mark);
  });
});
