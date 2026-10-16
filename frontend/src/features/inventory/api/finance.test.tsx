import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import type { ReversibleRecord } from "@/lib/records/movements";
import { errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import {
  TITLE_ID,
  aPurchase,
  aSale,
  aSaleItem,
  aTitle,
  aTitleSummary,
  anInputPurchase,
  financeSettings,
} from "../test/finance-factories";
import {
  fetchFinanceSettings,
  financeReadKeys,
  fromFixationItems,
  useSettledTitle,
  useWithdrawalMarkup,
} from "./finance";

function wrapper({ children }: { children: ReactNode }) {
  return <QueryClientProvider client={createTestQueryClient()}>{children}</QueryClientProvider>;
}

type Calls = { paths: string[]; queries: URLSearchParams[] };

function serveFinance({
  purchase = aPurchase(),
  inputPurchase = anInputPurchase(),
  sales = [aSale()],
  title = { status: 200 as const, body: { data: aTitle() } },
}: {
  purchase?: ReturnType<typeof aPurchase>;
  inputPurchase?: ReturnType<typeof anInputPurchase>;
  sales?: ReturnType<typeof aSale>[];
  title?: { status: 200; body: { data: ReturnType<typeof aTitle> } } | { status: 403 };
} = {}): Calls {
  const calls: Calls = { paths: [], queries: [] };
  server.use(
    http.get("/purchases/{id}", ({ request, response }) => {
      calls.paths.push(new URL(request.url).pathname);
      return response(200).json({ data: purchase });
    }),
    http.get("/input-purchases/{id}", ({ request, response }) => {
      calls.paths.push(new URL(request.url).pathname);
      return response(200).json({ data: inputPurchase });
    }),
    http.get("/sales", ({ request, response }) => {
      const url = new URL(request.url);
      calls.paths.push(url.pathname);
      calls.queries.push(url.searchParams);
      return response(200).json(pageOf(sales, 1));
    }),
    http.get("/titles/{id}", ({ request, response }) => {
      calls.paths.push(new URL(request.url).pathname);
      if (title.status === 403) {
        return response(403).json(errorBody("forbidden", "Você não tem permissão."));
      }
      return response(200).json(title.body);
    }),
  );
  return calls;
}

function renderSettled(
  record: ReversibleRecord,
  {
    movement = { id: "m1", origin_id: "op1" },
    canReadOperation = true,
    canReadTitles = true,
  }: {
    movement?: { id: string; origin_id: string | null };
    canReadOperation?: boolean;
    canReadTitles?: boolean;
  } = {},
) {
  return renderHook(
    () => useSettledTitle({ movement, record, canReadOperation, canReadTitles }),
    { wrapper },
  );
}

const settledPurchase = aPurchase(aTitleSummary({ title_has_settlements: true, title_status: "partial" }));

describe("finance settings read", () => {
  it("reads the withdrawal markup through the typed client", async () => {
    server.use(
      http.get("/finance/settings", ({ response }) =>
        response(200).json({ data: financeSettings({ withdrawal_markup_per_sack: 1_500 }) }),
      ),
    );

    await expect(fetchFinanceSettings()).resolves.toEqual(
      financeSettings({ withdrawal_markup_per_sack: 1_500 }),
    );
    const { result } = renderHook(() => useWithdrawalMarkup(), { wrapper });
    await waitFor(() => expect(result.current.data).toBe(1_500));
    expect(financeReadKeys.settings()).toEqual(["inventory-finance", "settings"]);
  });

  it("does not read while disabled and reports a failed read", async () => {
    let calls = 0;
    server.use(
      http.get("/finance/settings", ({ response }) => {
        calls += 1;
        return response(403).json(errorBody("forbidden", "Você não tem permissão."));
      }),
    );

    const disabled = renderHook(() => useWithdrawalMarkup({ enabled: false }), { wrapper });
    expect(disabled.result.current.fetchStatus).toBe("idle");
    expect(calls).toBe(0);

    const { result } = renderHook(() => useWithdrawalMarkup(), { wrapper });
    await waitFor(() => expect(result.current.isError).toBe(true));
    expect(calls).toBe(1);
  });
});

function comeBackToTheWindow() {
  act(() => {
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
  });
}

describe("fresh finance reads", () => {
  it("reads the markup again when the window gets the focus back and when it mounts again", async () => {
    let markup = 1_000;
    let calls = 0;
    server.use(
      http.get("/finance/settings", ({ response }) => {
        calls += 1;
        return response(200).json({ data: financeSettings({ withdrawal_markup_per_sack: markup }) });
      }),
    );
    const client = createTestQueryClient();
    const shared = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );

    const first = renderHook(() => useWithdrawalMarkup(), { wrapper: shared });
    await waitFor(() => expect(first.result.current.data).toBe(1_000));

    markup = 1_500;
    comeBackToTheWindow();
    await waitFor(() => expect(first.result.current.data).toBe(1_500));
    first.unmount();

    markup = 2_000;
    const second = renderHook(() => useWithdrawalMarkup(), { wrapper: shared });
    await waitFor(() => expect(second.result.current.data).toBe(2_000));
    expect(calls).toBe(3);
  });

  it("reads the conta again when the window gets the focus back, and drops a baixa that was reversed", async () => {
    let settled = true;
    const paths: string[] = [];
    server.use(
      http.get("/purchases/{id}", ({ request, response }) => {
        paths.push(new URL(request.url).pathname);
        return response(200).json({ data: aPurchase(aTitleSummary({ title_has_settlements: settled })) });
      }),
      http.get("/titles/{id}", ({ request, response }) => {
        paths.push(new URL(request.url).pathname);
        return response(200).json({ data: aTitle() });
      }),
    );

    const { result } = renderSettled("purchase");
    await waitFor(() => expect(result.current).toEqual({ titleId: TITLE_ID, amount: 10_980_000 }));

    settled = false;
    comeBackToTheWindow();

    await waitFor(() => expect(result.current).toBeNull());
    expect(paths.filter((path) => path === "/purchases/op1")).toHaveLength(2);
  });
});

describe("useSettledTitle", () => {
  it("finds a purchase's conta and reads its settled amount", async () => {
    const calls = serveFinance({ purchase: settledPurchase });

    const { result } = renderSettled("purchase");

    await waitFor(() => expect(result.current).toEqual({ titleId: TITLE_ID, amount: 10_980_000 }));
    expect(calls.paths).toEqual(["/purchases/op1", `/titles/${TITLE_ID}`]);
  });

  it("answers nothing when the conta has no baixa, without reading the title", async () => {
    const calls = serveFinance();

    const { result } = renderSettled("purchase");

    await waitFor(() => expect(calls.paths).toEqual(["/purchases/op1"]));
    expect(result.current).toBeNull();
  });

  it("gives no amount and no link without title:read", async () => {
    const calls = serveFinance({ purchase: settledPurchase });

    const { result } = renderSettled("purchase", { canReadTitles: false });

    await waitFor(() => expect(result.current).toEqual({ titleId: null, amount: null }));
    expect(calls.paths).toEqual(["/purchases/op1"]);
  });

  it("makes no call without the operation's read permission", async () => {
    const calls = serveFinance({ purchase: settledPurchase });

    const { result } = renderSettled("purchase", { canReadOperation: false });

    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(result.current).toBeNull();
    expect(calls.paths).toEqual([]);
  });

  it("keeps the link but drops the amount when the title read fails", async () => {
    serveFinance({ purchase: settledPurchase, title: { status: 403 } });

    const { result } = renderSettled("purchase");

    await waitFor(() => expect(result.current).toEqual({ titleId: TITLE_ID, amount: null }));
  });

  it("finds a purchase of supplies' conta by the movement's origin", async () => {
    const calls = serveFinance({
      inputPurchase: anInputPurchase(aTitleSummary({ title_has_settlements: true })),
    });

    const { result } = renderSettled("input_purchase", { movement: { id: "m5", origin_id: "ip1" } });

    await waitFor(() => expect(result.current).toEqual({ titleId: TITLE_ID, amount: 10_980_000 }));
    expect(calls.paths[0]).toBe("/input-purchases/ip1");
  });

  it("finds a sale by its movement", async () => {
    const calls = serveFinance({
      sales: [aSale(aTitleSummary({ title_has_settlements: true }))],
      title: { status: 200, body: { data: aTitle({ kind: "receivable", settled_amount: 300_000 }) } },
    });

    const { result } = renderSettled("sale", { movement: { id: "m4", origin_id: null } });

    await waitFor(() => expect(result.current).toEqual({ titleId: TITLE_ID, amount: 300_000 }));
    expect(calls.paths[0]).toBe("/sales");
    expect(calls.queries[0]?.get("movement_id")).toBe("m4");
  });

  it("warns about a sale priced by fixations from its items, with no amount", async () => {
    const calls = serveFinance({
      sales: [
        aSale({
          ...aTitleSummary({ title_id: null, title_has_settlements: null }),
          items: [
            aSaleItem({ fixation_receivable_id: "r1", fixation_receivable_status: "open" }),
            aSaleItem({ fixation_receivable_id: "r2", fixation_receivable_status: "partial" }),
          ],
        }),
      ],
    });

    const { result } = renderSettled("sale", { movement: { id: "m4", origin_id: null } });

    await waitFor(() => expect(result.current).toEqual({ titleId: null, amount: null }));
    expect(calls.paths).toEqual(["/sales"]);
  });

  it("answers nothing when no sale follows the movement", async () => {
    const calls = serveFinance({ sales: [] });

    const { result } = renderSettled("sale", { movement: { id: "m4", origin_id: null } });

    await waitFor(() => expect(calls.paths).toEqual(["/sales"]));
    expect(result.current).toBeNull();
  });
});

describe("fromFixationItems", () => {
  it("has settlements when any receivable is partial or settled", () => {
    expect(fromFixationItems([aSaleItem()])).toEqual({ titleId: null, hasSettlements: false });
    expect(
      fromFixationItems([aSaleItem({ fixation_receivable_status: "open" })]).hasSettlements,
    ).toBe(false);
    expect(
      fromFixationItems([aSaleItem({ fixation_receivable_status: "settled" })]).hasSettlements,
    ).toBe(true);
  });
});
