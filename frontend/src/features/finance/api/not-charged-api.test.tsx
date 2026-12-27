import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { TITLE_ID, aSettlement, aTitle } from "../test/factories";
import { OFFSET_ID, REASON, aPreview, anEntry, serveNotCharged } from "../test/not-charged";
import { commissionKeys, contractKeys, financeKeys, settlementKeys, titleKeys } from "./keys";
import {
  CHANGE_RECORDS_KEY,
  canOfferNotCharged,
  isNotChargedSettlement,
  liveNotChargedAmount,
  notChargedEntriesOf,
  usePreviewNotCharged,
  useRegisterNotCharged,
  useReverseNotCharged,
} from "./not-charged";

function setup() {
  const queryClient = createTestQueryClient();
  const invalidate = vi.spyOn(queryClient, "invalidateQueries");
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
  return { wrapper, invalidate };
}

const BODY = { amount: 140_500, settled_on: "2026-12-14", reason: REASON, version: 3 };

describe("Não cobrar hooks", () => {
  it("previews without invalidating anything", async () => {
    const served = serveNotCharged({ title: () => aTitle() });
    const { wrapper, invalidate } = setup();
    const { result } = renderHook(() => usePreviewNotCharged(TITLE_ID), { wrapper });
    await expect(result.current.mutateAsync(BODY)).resolves.toEqual(aPreview());
    expect(served.previews).toEqual([BODY]);
    expect(invalidate).not.toHaveBeenCalled();
  });

  it("registers with the preview token and reads the titles again", async () => {
    const served = serveNotCharged({ title: () => aTitle() });
    const { wrapper, invalidate } = setup();
    const { result } = renderHook(() => useRegisterNotCharged(TITLE_ID), { wrapper });
    await result.current.mutateAsync({ ...BODY, preview_token: "v1.token" });
    expect(served.registers).toEqual([{ ...BODY, preview_token: "v1.token" }]);
    await waitFor(() => expect(invalidate).toHaveBeenCalledWith({ queryKey: titleKeys.all }));
    for (const queryKey of [settlementKeys.all, contractKeys.all, commissionKeys.all, CHANGE_RECORDS_KEY]) {
      expect(invalidate).toHaveBeenCalledWith({ queryKey });
    }
  });

  it("reverses by the offset id with the title's version", async () => {
    const served = serveNotCharged({ title: () => aTitle() });
    const { wrapper, invalidate } = setup();
    const { result } = renderHook(() => useReverseNotCharged(), { wrapper });
    await result.current.mutateAsync({ offsetId: OFFSET_ID, reason: "Lançado na conta errada.", version: 4 });
    expect(served.reverses).toEqual([{ id: OFFSET_ID, body: { reason: "Lançado na conta errada.", version: 4 } }]);
    await waitFor(() => expect(invalidate).toHaveBeenCalledWith({ queryKey: titleKeys.all }));
    for (const queryKey of [settlementKeys.all, contractKeys.all, commissionKeys.all, CHANGE_RECORDS_KEY]) {
      expect(invalidate).toHaveBeenCalledWith({ queryKey });
    }
  });

  it("reads finance, the audit and the dashboard again after a pair, also when the answer of its reversal is lost", async () => {
    server.use(
      http.post("/intercompany-settlements", ({ response }) => response.untyped(Response.json({ data: {} }, { status: 201 }))),
      http.post("/intercompany-settlements/{id}/reverse", ({ response }) => response.untyped(Response.error())),
    );
    const { wrapper, invalidate } = setup();
    const { result } = renderHook(
      () => ({ register: useRegisterNotCharged(TITLE_ID, true), reverse: useReverseNotCharged() }),
      { wrapper },
    );
    const expectAll = () => {
      for (const queryKey of [financeKeys.all, CHANGE_RECORDS_KEY, ["dashboard"]]) {
        expect(invalidate).toHaveBeenCalledWith({ queryKey });
      }
    };
    await result.current.register.mutateAsync({ ...BODY, preview_token: "v1.token" });
    expectAll();
    invalidate.mockClear();
    await expect(
      result.current.reverse.mutateAsync({ offsetId: OFFSET_ID, pairId: "p1", reason: "Lançado na conta errada.", version: 4 }),
    ).rejects.toMatchObject({ status: 0 });
    expectAll();
  });

  it("refreshes the permissions on a 403", async () => {
    serveNotCharged({
      title: () => aTitle(),
      previews: [{ status: 403, code: "forbidden", message: "Sem permissão." }],
    });
    const { wrapper, invalidate } = setup();
    const { result } = renderHook(() => usePreviewNotCharged(TITLE_ID), { wrapper });
    await expect(result.current.mutateAsync(BODY)).rejects.toMatchObject({ status: 403 });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: companyKeys.all });
  });
});

describe("Não cobrar title helpers", () => {
  it("offers the action only to the owner, on an open title of an allowed origin", () => {
    const open = aTitle({ kind: "receivable" });
    expect(canOfferNotCharged(open, true)).toBe(true);
    expect(canOfferNotCharged(open, false)).toBe(false);
    expect(canOfferNotCharged(aTitle({ open_amount: 0 }), true)).toBe(false);
    expect(canOfferNotCharged(aTitle({ origin: "employee_payment" }), true)).toBe(false);
    expect(canOfferNotCharged(aTitle({ origin: "monthly_withholding" }), true)).toBe(false);
    expect(canOfferNotCharged(aTitle({ origin: "intercompany_receivable" }), true)).toBe(false);
    expect(canOfferNotCharged(aTitle({ origin: "sale", origin_status: "reverted" }), true)).toBe(false);
    expect(canOfferNotCharged(aTitle({ payroll: true }), true)).toBe(false);
    expect(canOfferNotCharged({ ...aTitle({ open_amount: 0 }), can_not_charge: true }, true)).toBe(true);
    expect(canOfferNotCharged({ ...aTitle(), can_not_charge: false }, true)).toBe(false);
  });

  it("still offers a title with a live broker's commission until can_not_charge exists: the API refuses it (not_charged_commission_pending) until N1d", () => {
    expect(canOfferNotCharged(aTitle({ kind: "receivable", origin: "sale", origin_id: "s" }), true)).toBe(true);
  });

  it("reads the live sum from the API and lists the newest first", () => {
    const older = anEntry({ offset_id: "a", amount: 100, created_at: "2026-12-10T10:00:00Z" });
    const reversed = anEntry({
      offset_id: "b",
      amount: 50,
      created_at: "2026-12-11T10:00:00Z",
      reversed: { by_name: "Carlos Lima", at: "2026-12-12T10:00:00Z", reason: "Foi lançado na conta errada." },
    });
    const title = { ...aTitle({ not_charged_amount: 100 }), not_charged: [older, reversed] };
    expect(liveNotChargedAmount(title)).toBe(100);
    expect(notChargedEntriesOf(title).map((entry) => entry.offset_id)).toEqual(["b", "a"]);
  });

  it("tells a Não cobrado settlement by the API's flag", () => {
    expect(isNotChargedSettlement(aSettlement())).toBe(false);
    expect(
      isNotChargedSettlement(
        aSettlement({ kind: "offset", account_id: null, offset: null, not_charged: true, offset_purpose: "not_charged" }),
      ),
    ).toBe(true);
    expect(
      isNotChargedSettlement(
        aSettlement({ kind: "offset", account_id: null, offset: { id: "o", contract_id: "c", sale_id: "s" } }),
      ),
    ).toBe(false);
  });
});
