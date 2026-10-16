import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import type { ReversibleRecord } from "@/lib/records/movements";
import { pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import {
  TITLE_ID,
  aPurchase,
  aSale,
  aTitle,
  aTitleSummary,
  anInputPurchase,
} from "../test/finance-factories";
import { fetchOperationTitle, fetchSettledAmount, useSettledTitle } from "./finance";

function wrapper({ children }: { children: ReactNode }) {
  return <QueryClientProvider client={createTestQueryClient()}>{children}</QueryClientProvider>;
}

function serve(summary: ReturnType<typeof aTitleSummary>) {
  const paths: string[] = [];
  server.use(
    http.get("/purchases/{id}", ({ request, response }) => {
      paths.push(new URL(request.url).pathname);
      return response(200).json({ data: aPurchase(summary) });
    }),
    http.get("/input-purchases/{id}", ({ request, response }) => {
      paths.push(new URL(request.url).pathname);
      return response(200).json({ data: anInputPurchase(summary) });
    }),
    http.get("/sales", ({ request, response }) => {
      paths.push(new URL(request.url).pathname);
      return response(200).json(pageOf([aSale(summary)], 1));
    }),
    http.get("/titles/{id}", ({ request, response }) => {
      paths.push(new URL(request.url).pathname);
      return response(200).json({ data: aTitle({ settled_amount: 0 }) });
    }),
  );
  return paths;
}

function renderSettled(record: ReversibleRecord, originId: string | null) {
  return renderHook(
    () =>
      useSettledTitle({
        movement: { id: "m1", origin_id: originId },
        record,
        canReadOperation: true,
        canReadTitles: true,
      }),
    { wrapper },
  );
}

describe("useSettledTitle, with nothing to warn about", () => {
  it.each<ReversibleRecord>(["purchase", "input_purchase"])(
    "makes no call for a %s movement that has no origin",
    async (record) => {
      const paths = serve(aTitleSummary({ title_has_settlements: true }));

      const { result } = renderSettled(record, null);

      await new Promise((resolve) => setTimeout(resolve, 60));
      expect(result.current).toBeNull();
      expect(paths).toEqual([]);
    },
  );

  it.each<ReversibleRecord>(["purchase", "input_purchase", "sale"])(
    "answers nothing for a %s without a conta (title_id null, title_has_settlements null)",
    async (record) => {
      const paths = serve(
        aTitleSummary({ title_id: null, title_has_settlements: null, title_amount: null }),
      );

      const { result } = renderSettled(record, "op1");

      await waitFor(() => expect(paths).toHaveLength(1));
      await new Promise((resolve) => setTimeout(resolve, 30));
      expect(result.current).toBeNull();
    },
  );

  it.each<ReversibleRecord>(["purchase", "input_purchase", "sale"])(
    "answers nothing for a %s whose conta has settlements reported as false",
    async (record) => {
      const paths = serve(aTitleSummary({ title_has_settlements: false }));

      const { result } = renderSettled(record, "op1");

      await waitFor(() => expect(paths).toHaveLength(1));
      await new Promise((resolve) => setTimeout(resolve, 30));
      expect(result.current).toBeNull();
      expect(paths.some((path) => path.startsWith("/titles/"))).toBe(false);
    },
  );
});

describe("finance reads for the estorno warning", () => {
  it("reads the settled amount of a title, zero included", async () => {
    serve(aTitleSummary());

    await expect(fetchSettledAmount(TITLE_ID)).resolves.toBe(0);
  });

  it("keeps an operation without a conta apart from one with a conta and no baixa", async () => {
    serve(aTitleSummary({ title_id: null, title_has_settlements: null }));
    await expect(fetchOperationTitle("purchase", { id: "m1", origin_id: "pu1" })).resolves.toEqual({
      titleId: null,
      hasSettlements: false,
    });

    serve(aTitleSummary({ title_has_settlements: false }));
    await expect(fetchOperationTitle("purchase", { id: "m1", origin_id: "pu1" })).resolves.toEqual({
      titleId: TITLE_ID,
      hasSettlements: false,
    });
  });
});
