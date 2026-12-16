import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import { createTestQueryClient } from "@/test/render";

import { TITLE_ID, aSettlement, aTitle } from "../test/factories";
import {
  ENCONTRO_ID,
  MEMBER_ID,
  aCandidate,
  aListItem,
  aReviewItem,
  anEncontro,
  anEncontroSettlement,
  serveEncontros,
} from "../test/encontros";
import {
  canOfferEncontro,
  fetchEncontrosCsv,
  isEncontroSettlement,
  isLiveEncontro,
  liveEncontroAmount,
  useCheckEncontroReview,
  useEncontroAuthors,
  useEncontroCandidates,
  useEncontroReviews,
  useEncontros,
  useRegisterEncontro,
  useReverseEncontro,
} from "./encontros";
import { encontroKeys, settlementKeys, titleKeys } from "./keys";

function setup() {
  const queryClient = createTestQueryClient();
  const invalidate = vi.spyOn(queryClient, "invalidateQueries");
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
  );
  return { wrapper, invalidate };
}

const BODY = {
  purpose: "encontro" as const,
  payable: { title_id: TITLE_ID, installment_number: 1, version: 3 },
  receivable: { title_id: "r", installment_number: 1, version: 5 },
  amount: 4_918_500,
  settled_on: "2026-09-25",
  reason: "Acordo de 25/09",
};

describe("encontro hooks", () => {
  it("reads the candidates of a title", async () => {
    const served = serveEncontros({ candidates: [aCandidate()] });
    const { wrapper } = setup();
    const { result } = renderHook(() => useEncontroCandidates(TITLE_ID), { wrapper });
    await waitFor(() => expect(result.current.data).toEqual([aCandidate()]));
    expect(served.candidates).toEqual([TITLE_ID]);
  });

  it("registers with purpose encontro and returns the encontro", async () => {
    const served = serveEncontros();
    const { wrapper } = setup();
    const { result } = renderHook(() => useRegisterEncontro(), { wrapper });
    await expect(result.current.mutateAsync(BODY)).resolves.toEqual(anEncontro());
    expect(served.registers).toEqual([BODY]);
  });

  it("reverses with the reason, the acting title and its version, and reads everything again", async () => {
    const served = serveEncontros();
    const { wrapper, invalidate } = setup();
    const { result } = renderHook(() => useReverseEncontro(), { wrapper });
    await result.current.mutateAsync({ offsetId: ENCONTRO_ID, reason: "Valor digitado errado.", title_id: TITLE_ID, version: 4 });
    expect(served.reverses).toEqual([
      { id: ENCONTRO_ID, body: { reason: "Valor digitado errado.", title_id: TITLE_ID, version: 4 } },
    ]);
    await waitFor(() => expect(invalidate).toHaveBeenCalledWith({ queryKey: titleKeys.all }));
    expect(invalidate).toHaveBeenCalledWith({ queryKey: settlementKeys.all });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: encontroKeys.all });
  });

  it("refreshes the permissions on a 403", async () => {
    serveEncontros({ register: [{ status: 403, code: "forbidden", message: "Sem permissão." }] });
    const { wrapper, invalidate } = setup();
    const { result } = renderHook(() => useRegisterEncontro(), { wrapper });
    await expect(result.current.mutateAsync(BODY)).rejects.toMatchObject({ status: 403 });
    expect(invalidate).toHaveBeenCalledWith({ queryKey: companyKeys.all });
  });

  it("lists with the filters as query parameters", async () => {
    const served = serveEncontros({ list: () => [aListItem()] });
    const { wrapper } = setup();
    const { result } = renderHook(
      () => useEncontros({ purpose: "encontro", payable_author: "same", status: "all", page: 1, per_page: 20 }),
      { wrapper },
    );
    await waitFor(() => expect(result.current.data?.meta.total).toBe(1));
    const query = served.lists[0];
    expect(query?.get("purpose")).toBe("encontro");
    expect(query?.get("payable_author")).toBe("same");
  });

  it("reads the authors, the reviews and marks one as checked", async () => {
    const served = serveEncontros({ reviews: () => [aReviewItem()] });
    const { wrapper, invalidate } = setup();
    const authors = renderHook(() => useEncontroAuthors(), { wrapper });
    await waitFor(() => expect(authors.result.current.data).toEqual([{ id: MEMBER_ID, name: "Ana Souza" }]));
    const reviews = renderHook(() => useEncontroReviews("checked"), { wrapper });
    await waitFor(() => expect(reviews.result.current.data).toHaveLength(1));
    expect(served.reviews[0]?.get("status")).toBe("checked");
    const check = renderHook(() => useCheckEncontroReview(), { wrapper });
    const body = { offset_id: ENCONTRO_ID, operation_kind: "purchase" as const, operation_id: "op" };
    await check.result.current.mutateAsync(body);
    expect(served.checks).toEqual([body]);
    expect(invalidate).toHaveBeenCalledWith({ queryKey: encontroKeys.all });
  });

  it("downloads the CSV with the filters and no paging", async () => {
    const served = serveEncontros();
    const blob = await fetchEncontrosCsv({ purpose: "encontro", partner_id: "p" });
    expect(blob.size).toBeGreaterThan(0);
    expect(served.exports[0]?.get("partner_id")).toBe("p");
    expect(served.exports[0]?.has("page")).toBe(false);
  });
});

describe("encontro helpers", () => {
  it("tells an encontro from a payment, a barter and a Não cobrado", () => {
    expect(isEncontroSettlement(aSettlement())).toBe(false);
    expect(
      isEncontroSettlement(aSettlement({ kind: "offset", offset: { id: "o", contract_id: "c", sale_id: "s" } })),
    ).toBe(false);
    expect(isEncontroSettlement(aSettlement({ kind: "offset", offset: null }))).toBe(false);
    expect(isEncontroSettlement(anEncontroSettlement())).toBe(true);
  });

  it("sums only the live encontros, per parcela when asked", () => {
    const live = anEncontroSettlement({}, { id: "a", amount: 100, installment_number: 1 });
    const second = anEncontroSettlement({}, { id: "b", amount: 30, installment_number: 2 });
    const reversed = anEncontroSettlement(
      { reversed: { by_name: "Carlos Lima", at: "2026-09-27T10:00:00Z", reason: "Valor digitado errado." } },
      { id: "c", amount: 50, deleted_at: "2026-09-27T10:00:00Z" },
    );
    expect(isLiveEncontro(reversed)).toBe(false);
    expect(liveEncontroAmount([live, second, reversed, aSettlement()])).toBe(130);
    expect(liveEncontroAmount([live, second, reversed], 2)).toBe(30);
  });

  it("offers the action to the owner or to settlement:create, following can_encontro when it is there", () => {
    const open = aTitle();
    expect(canOfferEncontro(open, { canCreate: true, isOwner: false })).toBe(true);
    expect(canOfferEncontro(open, { canCreate: false, isOwner: true })).toBe(true);
    expect(canOfferEncontro(open, { canCreate: false, isOwner: false })).toBe(false);
    expect(canOfferEncontro({ ...open, can_encontro: false }, { canCreate: true, isOwner: true })).toBe(false);
    expect(canOfferEncontro(aTitle({ open_amount: 0 }), { canCreate: true, isOwner: true })).toBe(false);
    expect(canOfferEncontro(aTitle({ partner_id: null }), { canCreate: true, isOwner: true })).toBe(false);
    expect(canOfferEncontro(aTitle({ partner_name: null }), { canCreate: true, isOwner: true })).toBe(false);
    expect(canOfferEncontro(aTitle({ origin: "employee_payment" }), { canCreate: true, isOwner: true })).toBe(false);
    expect(canOfferEncontro(aTitle({ origin: "monthly_withholding" }), { canCreate: true, isOwner: true })).toBe(false);
    expect(canOfferEncontro(aTitle({ payroll: true }), { canCreate: true, isOwner: true })).toBe(false);
  });
});
