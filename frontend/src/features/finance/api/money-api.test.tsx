import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import { movementKeys } from "@/lib/records/movements";
import { aMovement, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import {
  FREIGHT_ID,
  INPUT_PURCHASE_ID,
  SETTLEMENT_ID,
  TICKET_ID,
  TITLE_ID,
  aFreight,
  aSettlement,
  aTicket,
  aTitle,
  anInputPurchase,
} from "../test/factories";
import { useFixation } from "./fixations";
import { useFreights, useRegisterFreight, useRemoveFreight, useUpdateFreight } from "./freights";
import { useInputPurchases, useRegisterInputPurchase } from "./input-purchases";
import {
  employeePaymentKeys,
  financeAccountKeys,
  fixationKeys,
  freightKeys,
  inputPurchaseKeys,
  purchaseKeys,
  titleKeys,
  transactionKeys,
} from "./keys";
import { useRegisterSettlement, useRemoveSettlement } from "./settlements";
import { fetchOperationMovements, fetchTicket, fetchTicketsByCode, operationMovementParams } from "./stock";
import {
  overdueTitleParams,
  useOverdueTitles,
  useRegisterTitle,
  useRemoveTitle,
  useTitle,
  useTitles,
  useUpdateTitle,
} from "./titles";

function wrapperWith(client = createTestQueryClient()) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
}

function invalidatedKeys(spy: ReturnType<typeof vi.spyOn>): unknown[] {
  return spy.mock.calls.map((call: unknown[]) => (call[0] as { queryKey: unknown }).queryKey);
}

const totals = { open_amount: 184_000, overdue_amount: 0 };

describe("titles", () => {
  it("lists the contas with the filters and the totals, and reads one with its baixas", async () => {
    const queries: URLSearchParams[] = [];
    server.use(
      http.get("/titles", ({ request, response }) => {
        queries.push(new URL(request.url).searchParams);
        return response(200).json({ data: [aTitle()], meta: { page: 1, per_page: 20, total: 1, totals } });
      }),
      http.get("/titles/{id}", ({ response }) => response(200).json({ data: aTitle({ settlements: [aSettlement()] }) })),
    );
    const wrapper = wrapperWith();
    const list = renderHook(() => useTitles({ kind: "payable", status: "open", page: 1, per_page: 20 }), { wrapper });
    await waitFor(() => expect(list.result.current.data?.meta.totals).toEqual(totals));
    expect(queries[0]?.get("kind")).toBe("payable");
    const strip = renderHook(() => useOverdueTitles("receivable"), { wrapper });
    await waitFor(() => expect(strip.result.current.isSuccess).toBe(true));
    expect(Object.fromEntries(queries[1] ?? [])).toEqual({ kind: "receivable", status: "overdue", page: "1", per_page: "1" });
    expect(overdueTitleParams("payable")).toEqual({ kind: "payable", status: "overdue", page: 1, per_page: 1 });
    const one = renderHook(() => useTitle(TITLE_ID), { wrapper });
    await waitFor(() => expect(one.result.current.data?.settlements).toHaveLength(1));
  });

  it("registers, updates and removes a conta, refreshing what shows it", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.post("/titles", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aTitle() });
      }),
      http.patch("/titles/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...aTitle({ description: "Nova" }), warnings: [] } });
      }),
      http.delete("/titles/{id}", ({ response }) => response(200).json({ data: aTitle() })),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const wrapper = wrapperWith(client);

    const register = renderHook(() => useRegisterTitle("payable"), { wrapper });
    await register.result.current.mutateAsync({
      kind: "payable",
      partner_id: "p",
      description: "Energia",
      category_id: "c",
      installments: [{ due_on: "2026-11-02", amount: 184_000 }],
    });
    expect(client.getQueryData(titleKeys.detail(TITLE_ID))).toMatchObject({ id: TITLE_ID });
    expect(invalidatedKeys(spy)).toContainEqual(titleKeys.lists());

    spy.mockClear();
    const update = renderHook(() => useUpdateTitle(TITLE_ID), { wrapper });
    await update.result.current.mutateAsync({ description: "Nova", version: 3 });
    expect(client.getQueryData(titleKeys.detail(TITLE_ID))).toMatchObject({ description: "Nova" });
    expect(invalidatedKeys(spy)).toEqual(
      expect.arrayContaining([titleKeys.all, purchaseKeys.all, inputPurchaseKeys.all, freightKeys.all, fixationKeys.all]),
    );

    spy.mockClear();
    const remove = renderHook(() => useRemoveTitle(), { wrapper });
    await remove.result.current.mutateAsync(TITLE_ID);
    await waitFor(() => expect(invalidatedKeys(spy)).toContainEqual(titleKeys.lists()));
    expect(invalidatedKeys(spy)).not.toContainEqual(titleKeys.all);
    expect(bodies).toEqual([
      expect.objectContaining({ kind: "payable" }),
      { description: "Nova", version: 3 },
    ]);
  });

  it("refreshes the member's permissions after a 403", async () => {
    server.use(
      http.post("/titles", ({ response }) => response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação."))),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const register = renderHook(() => useRegisterTitle("payable"), { wrapper: wrapperWith(client) });
    await expect(
      register.result.current.mutateAsync({ kind: "payable", partner_id: "p", description: "x", category_id: "c", installments: [] }),
    ).rejects.toMatchObject({ status: 403 });
    expect(invalidatedKeys(spy)).toContainEqual(companyKeys.all);
  });
});

describe("settlements", () => {
  it("gives and estorna a baixa, refreshing the contas, the lançamentos and the accounts", async () => {
    const bodies: unknown[] = [];
    const reversals: unknown[] = [];
    server.use(
      http.post("/settlements", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aSettlement() });
      }),
      http.delete("/settlements/{id}", async ({ params, request, response }) => {
        reversals.push({ id: params.id, body: await request.json() });
        return response(200).json({ data: aSettlement() });
      }),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const wrapper = wrapperWith(client);
    const register = renderHook(() => useRegisterSettlement(), { wrapper });
    await register.result.current.mutateAsync({
      title_id: TITLE_ID,
      installment_number: 1,
      account_id: "a",
      amount: 100,
      settled_on: "2026-11-10",
      version: 3,
    });
    expect(invalidatedKeys(spy)).toEqual(
      expect.arrayContaining([
        titleKeys.all,
        transactionKeys.all,
        financeAccountKeys.all,
        purchaseKeys.all,
        employeePaymentKeys.all,
      ]),
    );
    spy.mockClear();
    const remove = renderHook(() => useRemoveSettlement(), { wrapper });
    await remove.result.current.mutateAsync({ id: SETTLEMENT_ID, reason: "Lançada em duplicidade." });
    await waitFor(() => expect(invalidatedKeys(spy)).toContainEqual(transactionKeys.all));
    expect(bodies).toHaveLength(1);
    expect(reversals).toEqual([{ id: SETTLEMENT_ID, body: { reason: "Lançada em duplicidade." } }]);
  });
});

describe("freights", () => {
  it("lists, registers, updates and removes freights, refreshing the payables", async () => {
    const queries: URLSearchParams[] = [];
    server.use(
      http.get("/freights", ({ request, response }) => {
        queries.push(new URL(request.url).searchParams);
        return response(200).json({ data: [aFreight()], meta: { page: 1, per_page: 20, total: 1 } });
      }),
      http.post("/freights", ({ response }) => response(201).json({ data: aFreight() })),
      http.patch("/freights/{id}", ({ response }) => response(200).json({ data: aFreight({ terms: "fob" }) })),
      http.delete("/freights/{id}", ({ response }) => response(200).json({ data: aFreight() })),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const wrapper = wrapperWith(client);
    const list = renderHook(() => useFreights({ company_pays: true, page: 1, per_page: 20 }), { wrapper });
    await waitFor(() => expect(list.result.current.data?.data).toHaveLength(1));
    expect(queries[0]?.get("company_pays")).toBe("true");

    const register = renderHook(() => useRegisterFreight(), { wrapper });
    await register.result.current.mutateAsync({ terms: "cif", carrier_id: "c", company_pays: false });
    expect(invalidatedKeys(spy)).toEqual(expect.arrayContaining([freightKeys.lists(), titleKeys.all]));

    const update = renderHook(() => useUpdateFreight(FREIGHT_ID), { wrapper });
    await update.result.current.mutateAsync({ terms: "fob" });
    expect(client.getQueryData(freightKeys.detail(FREIGHT_ID))).toMatchObject({ terms: "fob" });

    spy.mockClear();
    const remove = renderHook(() => useRemoveFreight(), { wrapper });
    await remove.result.current.mutateAsync(FREIGHT_ID);
    await waitFor(() => expect(invalidatedKeys(spy)).toContainEqual(titleKeys.all));
  });
});

describe("input purchases and the stock", () => {
  it("lists and registers purchases of supplies, refreshing the stock and the money", async () => {
    server.use(
      http.get("/input-purchases", ({ response }) =>
        response(200).json({ data: [anInputPurchase()], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
      http.post("/input-purchases", ({ response }) => response(201).json({ data: anInputPurchase() })),
    );
    const client = createTestQueryClient();
    const spy = vi.spyOn(client, "invalidateQueries");
    const wrapper = wrapperWith(client);
    const list = renderHook(() => useInputPurchases({ status: "registered" }), { wrapper });
    await waitFor(() => expect(list.result.current.data?.meta.total).toBe(1));
    const register = renderHook(() => useRegisterInputPurchase(), { wrapper });
    await register.result.current.mutateAsync({
      supplier_id: "s",
      purchased_on: "2026-10-14",
      category_id: "c",
      items: [{ product_id: "p", quantity: 1, cost: 1 }],
      installments: [{ due_on: "2026-10-14", amount: 1 }],
    });
    expect(client.getQueryData(inputPurchaseKeys.detail(INPUT_PURCHASE_ID))).toMatchObject({ id: INPUT_PURCHASE_ID });
    expect(invalidatedKeys(spy)).toEqual(
      expect.arrayContaining([inputPurchaseKeys.lists(), titleKeys.all, movementKeys.all, transactionKeys.all]),
    );
  });

  it("reads an operation's movements, a ticket by its code and a fixation", async () => {
    const queries: URLSearchParams[] = [];
    server.use(
      http.get("/movements", ({ request, response }) => {
        queries.push(new URL(request.url).searchParams);
        return response(200).json({ data: [aMovement()], meta: { page: 1, per_page: 100, total: 1 } });
      }),
      http.get("/tickets", ({ request, response }) => {
        queries.push(new URL(request.url).searchParams);
        return response(200).json({ data: [aTicket()], meta: { page: 1, per_page: 20, total: 1 } });
      }),
      http.get("/tickets/{id}", ({ response }) => response(200).json({ data: aTicket() })),
      http.get("/fixations/{id}", ({ response }) =>
        response(200).json({
          data: {
            id: "f1",
            contract_id: "k1",
            created_at: "2026-10-01T12:00:00Z",
            fixed_on: "2026-10-01",
            free_quantity: 0,
            price_per_sack: 12_000,
            quantity: 60_000,
            receivable_amount: null,
            receivable_id: null,
            receivable_status: null,
            used_quantity: 0,
          },
        }),
      ),
    );
    await fetchOperationMovements(operationMovementParams("input_purchase", INPUT_PURCHASE_ID));
    expect(queries[0]?.get("origin")).toBe("input_purchase");
    expect(queries[0]?.get("origin_id")).toBe(INPUT_PURCHASE_ID);
    expect(await fetchTicketsByCode("48213")).toHaveLength(1);
    expect(queries[1]?.get("scale_code")).toBe("48213");
    expect((await fetchTicket(TICKET_ID)).scale_code).toBe("48213");
    const fixation = renderHook(() => useFixation("f1"), { wrapper: wrapperWith() });
    await waitFor(() => expect(fixation.result.current.data?.contract_id).toBe("k1"));
    const none = renderHook(() => useFixation(null), { wrapper: wrapperWith() });
    expect(none.result.current.fetchStatus).toBe("idle");
  });
});
