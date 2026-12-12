import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { movementKeys } from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { createTestQueryClient } from "@/test/render";

import {
  categoryReportKeys,
  commissionKeys,
  contractKeys,
  contractsTotalsKeys,
  fixationKeys,
  purchaseKeys,
  purchaseWithholdingKeys,
  saleKeys,
  titleKeys,
} from "../../api/keys";
import { TICKET_ID } from "../../test/factories";
import { aPurchaseSplitView, aSplitPurchase, aSplitSale } from "../test/factories";
import { serveFixPurchase, serveLinkPurchase, serveRegisterSplit, serveSetAllocations } from "../test/serve";
import { splitKeys } from "./keys";
import { useFixPurchase, useLinkPurchaseTicket, useRegisterPurchaseSplit, useSetAllocations } from "./split-api";

function wrapperWith(client = createTestQueryClient()) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
}

function invalidatedKeys(spy: ReturnType<typeof vi.spyOn>): unknown[] {
  return spy.mock.calls.map((call: unknown[]) => (call[0] as { queryKey: unknown }).queryKey);
}

const PURCHASE_SIDE = [
  purchaseKeys.all,
  titleKeys.all,
  contractKeys.all,
  commissionKeys.all,
  categoryReportKeys.all,
  purchaseWithholdingKeys.all,
  movementKeys.all,
  stockBalanceKeys.all,
  contractsTotalsKeys.all,
  splitKeys.all,
];

describe("split writes refresh what they change", () => {
  it("a sale allocation change refreshes the sale side, the category report and the split views", async () => {
    const sale = aSplitSale();
    serveSetAllocations(() => sale);
    const client = createTestQueryClient();
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(() => useSetAllocations(sale.id), { wrapper: wrapperWith(client) });
    await result.current.mutateAsync({ version: sale.version, allocations: [] });
    expect(invalidatedKeys(invalidate)).toEqual(
      expect.arrayContaining([
        saleKeys.all,
        titleKeys.all,
        contractKeys.all,
        commissionKeys.all,
        fixationKeys.all,
        categoryReportKeys.all,
        contractsTotalsKeys.all,
        splitKeys.all,
      ]),
    );
  });

  it("a purchase split, a fixação and a link refresh the purchase side, stock, withholdings and reports", async () => {
    const purchase = aSplitPurchase();
    serveRegisterSplit(() => aPurchaseSplitView());
    serveFixPurchase(() => purchase);
    serveLinkPurchase(() => purchase);
    const client = createTestQueryClient();
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const { result } = renderHook(
      () => ({
        register: useRegisterPurchaseSplit(),
        fix: useFixPurchase(purchase.id),
        link: useLinkPurchaseTicket(purchase.id),
      }),
      { wrapper: wrapperWith(client) },
    );
    await result.current.register.mutateAsync({ ticket_id: TICKET_ID, purchased_on: "2026-12-01", expected_in_deposit: 0, lines: [] });
    expect(invalidatedKeys(invalidate)).toEqual(expect.arrayContaining(PURCHASE_SIDE));
    invalidate.mockClear();
    await result.current.fix.mutateAsync({ fixed_on: "2026-12-01" });
    expect(invalidatedKeys(invalidate)).toEqual(expect.arrayContaining(PURCHASE_SIDE));
    invalidate.mockClear();
    await result.current.link.mutateAsync({ ticket_id: null });
    expect(invalidatedKeys(invalidate)).toEqual(expect.arrayContaining(PURCHASE_SIDE));
  });
});
