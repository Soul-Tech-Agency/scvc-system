import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import {
  aCategory,
  aReportLine,
  aTransaction,
  anAccount,
  anAccountDetail,
  someSettings,
} from "../test/factories";
import {
  fetchAccounts,
  registerAccount,
  removeAccount,
  transferBetweenAccounts,
  updateAccount,
  useAccount,
  useAccounts,
  useRegisterAccount,
  useRemoveAccount,
  useRestoreAccount,
  useTransfer,
  useUpdateAccount,
} from "./accounts";
import {
  fetchCategoryReport,
  registerCategory,
  removeCategory,
  renameCategory,
  useCategories,
  useCategoryReport,
  useRegisterCategory,
  useRemoveCategory,
  useRenameCategory,
} from "./categories";
import {
  categoryKeys,
  categoryReportKeys,
  financeAccountKeys,
  financeSettingsKeys,
  harvestPositionKeys,
  receivingCapacityKeys,
  removedAccountKeys,
  titleKeys,
  transactionKeys,
  withdrawalKeys,
} from "./keys";
import {
  countWithdrawals,
  updateFinanceSettings,
  useFinanceSettings,
  usePendingWithdrawalCount,
  useUpdateFinanceSettings,
} from "./settings";
import {
  registerTransaction,
  removeTransaction,
  useRegisterTransaction,
  useRemoveTransaction,
  useTransactions,
} from "./transactions";

function wrapperWith(client = createTestQueryClient()) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
}

function invalidatedKeys(spy: ReturnType<typeof vi.spyOn>): unknown[] {
  return spy.mock.calls.map((call: unknown[]) => (call[0] as { queryKey: unknown }).queryKey);
}

describe("finance query keys", () => {
  it("roots every resource under finance so one prefix refreshes the module", () => {
    expect(financeAccountKeys.list({ page: 1, per_page: 100 })).toEqual([
      "finance",
      "accounts",
      "list",
      { page: 1, per_page: 100 },
    ]);
    expect(financeAccountKeys.detail("a1")).toEqual(["finance", "accounts", "detail", "a1"]);
    expect(transactionKeys.lists()).toEqual(["finance", "transactions", "list"]);
    expect(categoryReportKeys.report({ from: "2026-10-01", to: "2026-10-31" })).toEqual([
      "finance",
      "category-report",
      { from: "2026-10-01", to: "2026-10-31" },
    ]);
    expect(financeSettingsKeys.detail()).toEqual(["finance", "settings", "detail"]);
    expect(titleKeys.all).toEqual(["finance", "titles"]);
  });
});

describe("accounts api", () => {
  it("lists, registers, updates, removes, and transfers through the typed client", async () => {
    let query = "";
    const bodies: unknown[] = [];
    server.use(
      http.get("/accounts", ({ request, response }) => {
        query = new URL(request.url).search;
        return response(200).json({ data: [anAccount()], meta: { page: 1, per_page: 100, total: 1 } });
      }),
      http.post("/accounts", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: anAccount() });
      }),
      http.patch("/accounts/{id}", async ({ request, params, response }) => {
        bodies.push({ id: params.id, ...((await request.json()) as object) });
        return response(200).json({ data: anAccountDetail(anAccount({ name: "Sicredi" })) });
      }),
      http.delete("/accounts/{id}", ({ response }) =>
        response(200).json({ data: anAccount({ deleted_at: "2026-10-15T10:00:00Z" }) }),
      ),
      http.post("/accounts/{id}/transfer", async ({ request, params, response }) => {
        bodies.push({ from: params.id, ...((await request.json()) as object) });
        return response(201).json({
          data: {
            transfer_id: "t1",
            outgoing: aTransaction({ origin: "transfer" }),
            incoming: aTransaction({ origin: "transfer", direction: "in" }),
          },
        });
      }),
    );

    await expect(fetchAccounts({ page: 1, per_page: 100 })).resolves.toMatchObject({ meta: { total: 1 } });
    expect(query).toBe("?page=1&per_page=100");
    await registerAccount({ name: "Caixa", kind: "cash", opening_balance: -500, opening_on: "2026-10-01" });
    await expect(updateAccount("a1", { name: "Sicredi" })).resolves.toMatchObject({ name: "Sicredi" });
    await expect(removeAccount("a1")).resolves.toMatchObject({ deleted_at: "2026-10-15T10:00:00Z" });
    await expect(
      transferBetweenAccounts("a1", {
        to_account_id: "a2",
        amount: 500_000,
        occurred_on: "2026-10-10",
        description: "Transferência entre contas",
      }),
    ).resolves.toMatchObject({ transfer_id: "t1" });

    expect(bodies).toEqual([
      { name: "Caixa", kind: "cash", opening_balance: -500, opening_on: "2026-10-01" },
      { id: "a1", name: "Sicredi" },
      {
        from: "a1",
        to_account_id: "a2",
        amount: 500_000,
        occurred_on: "2026-10-10",
        description: "Transferência entre contas",
      },
    ]);
  });

  it("refuses a removal with balance with the API's code", async () => {
    server.use(
      http.delete("/accounts/{id}", ({ response }) =>
        response(422).json(
          errorBody("account_has_balance", "A conta ainda tem saldo. Zere o saldo antes de remover."),
        ),
      ),
    );
    await expect(removeAccount("a1")).rejects.toMatchObject({ status: 422, code: "account_has_balance" });
  });

  it("reads the list and one account, and refreshes what each change touches", async () => {
    server.use(
      http.get("/accounts", ({ response }) =>
        response(200).json({ data: [anAccount()], meta: { page: 1, per_page: 100, total: 1 } }),
      ),
      http.get("/accounts/{id}", ({ response }) => response(200).json({ data: anAccountDetail() })),
      http.post("/accounts", ({ response }) => response(201).json({ data: anAccount() })),
      http.patch("/accounts/{id}", ({ response }) => response(200).json({ data: anAccountDetail() })),
      http.delete("/accounts/{id}", ({ response }) => response(200).json({ data: anAccount() })),
      http.post("/accounts/{id}/restore", ({ response }) => response(200).json({ data: anAccount() })),
      http.post("/accounts/{id}/transfer", ({ response }) =>
        response(201).json({
          data: { transfer_id: "t1", outgoing: aTransaction(), incoming: aTransaction() },
        }),
      ),
    );
    const client = createTestQueryClient();
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const wrapper = wrapperWith(client);

    const list = renderHook(() => useAccounts(), { wrapper });
    await waitFor(() => expect(list.result.current.isSuccess).toBe(true));
    const one = renderHook(() => useAccount("a1"), { wrapper });
    await waitFor(() => expect(one.result.current.data?.name).toBe("Sicredi Principal"));
    const none = renderHook(() => useAccount(null), { wrapper });
    expect(none.result.current.fetchStatus).toBe("idle");

    const register = renderHook(() => useRegisterAccount(), { wrapper });
    await register.result.current.mutateAsync({
      name: "Caixa",
      kind: "cash",
      opening_balance: 0,
      opening_on: "2026-10-01",
    });
    expect(invalidatedKeys(invalidate)).toEqual([financeAccountKeys.lists()]);

    invalidate.mockClear();
    const update = renderHook(() => useUpdateAccount("a1"), { wrapper });
    await update.result.current.mutateAsync({ name: "Sicredi" });
    expect(invalidatedKeys(invalidate)).toEqual([
      financeAccountKeys.detail("a1"),
      financeAccountKeys.lists(),
      transactionKeys.lists(),
    ]);

    invalidate.mockClear();
    const remove = renderHook(() => useRemoveAccount(), { wrapper });
    await remove.result.current.mutateAsync("a1");
    expect(invalidatedKeys(invalidate)).toEqual([financeAccountKeys.lists(), removedAccountKeys.all]);

    invalidate.mockClear();
    const restore = renderHook(() => useRestoreAccount(), { wrapper });
    await restore.result.current.mutateAsync({ id: "a1", version: 1 });
    expect(invalidatedKeys(invalidate)).toEqual([financeAccountKeys.all, transactionKeys.lists()]);

    invalidate.mockClear();
    const transfer = renderHook(() => useTransfer(), { wrapper });
    await transfer.result.current.mutateAsync({
      from: "a1",
      body: { to_account_id: "a2", amount: 1, occurred_on: "2026-10-10", description: "x" },
    });
    expect(invalidatedKeys(invalidate)).toEqual([
      transactionKeys.all,
      financeAccountKeys.all,
      categoryReportKeys.all,
    ]);
  });

  it("refreshes the member's permissions when a change answers 403", async () => {
    server.use(
      http.post("/accounts", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const client = createTestQueryClient();
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const register = renderHook(() => useRegisterAccount(), { wrapper: wrapperWith(client) });
    await expect(
      register.result.current.mutateAsync({ name: "x", kind: "cash", opening_balance: 0, opening_on: "2026-10-01" }),
    ).rejects.toMatchObject({ status: 403 });
    expect(invalidatedKeys(invalidate)).toEqual([companyKeys.all]);
  });
});

describe("transactions api", () => {
  it("lists with the filters, registers, and removes", async () => {
    let query = "";
    const bodies: unknown[] = [];
    server.use(
      http.get("/transactions", ({ request, response }) => {
        query = new URL(request.url).search;
        return response(200).json({ data: [aTransaction()], meta: { page: 1, per_page: 20, total: 1 } });
      }),
      http.post("/transactions", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aTransaction() });
      }),
      http.delete("/transactions/{id}", ({ response }) => response(200).json({ data: aTransaction() })),
    );
    const client = createTestQueryClient();
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const wrapper = wrapperWith(client);

    const list = renderHook(
      () =>
        useTransactions({
          page: 1,
          per_page: 20,
          account_id: "a1",
          from: "2026-10-01",
          to: "2026-10-31",
          direction: "out",
          category_id: "c1",
        }),
      { wrapper },
    );
    await waitFor(() => expect(list.result.current.isSuccess).toBe(true));
    expect(query).toBe(
      "?page=1&per_page=20&account_id=a1&from=2026-10-01&to=2026-10-31&direction=out&category_id=c1",
    );

    const register = renderHook(() => useRegisterTransaction(), { wrapper });
    const body = {
      account_id: "a1",
      direction: "out",
      amount: 3_800,
      occurred_on: "2026-10-09",
      description: "Tarifa",
      category_id: "c1",
    };
    await register.result.current.mutateAsync(body);
    expect(bodies).toEqual([body]);
    expect(invalidatedKeys(invalidate)).toEqual([
      transactionKeys.all,
      financeAccountKeys.all,
      categoryReportKeys.all,
    ]);

    invalidate.mockClear();
    const remove = renderHook(() => useRemoveTransaction(), { wrapper });
    await remove.result.current.mutateAsync("t1");
    expect(invalidatedKeys(invalidate)).toEqual([
      transactionKeys.all,
      financeAccountKeys.all,
      categoryReportKeys.all,
    ]);
  });

  it("refuses the removal of a baixa's lançamento and a mismatched category with the API's codes", async () => {
    server.use(
      http.post("/transactions", ({ response }) =>
        response(422).json(
          errorBody(
            "category_kind_mismatch",
            "Use uma categoria de despesa para saídas e contas a pagar, e uma de receita para entradas e contas a receber.",
          ),
        ),
      ),
      http.delete("/transactions/{id}", ({ response }) =>
        response(422).json(
          errorBody("transaction_from_settlement", "Este lançamento é de uma baixa: estorne a baixa para removê-lo."),
        ),
      ),
    );
    await expect(removeTransaction("t1")).rejects.toMatchObject({ code: "transaction_from_settlement" });
    await expect(
      registerTransaction({
        account_id: "a1",
        direction: "in",
        amount: 1,
        occurred_on: "2026-10-01",
        description: "x",
        category_id: "c1",
      }),
    ).rejects.toMatchObject({ status: 422, code: "category_kind_mismatch" });
  });
});

describe("categories api", () => {
  it("lists by kind, registers, renames with the name only, and removes", async () => {
    let query = "";
    const bodies: unknown[] = [];
    server.use(
      http.get("/categories", ({ request, response }) => {
        query = new URL(request.url).search;
        return response(200).json({ data: [aCategory()], meta: { page: 1, per_page: 100, total: 1 } });
      }),
      http.post("/categories", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aCategory() });
      }),
      http.patch("/categories/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...aCategory({ name: "Luz" }), warnings: [] } });
      }),
      http.delete("/categories/{id}", ({ response }) => response(200).json({ data: aCategory() })),
    );
    const client = createTestQueryClient();
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const wrapper = wrapperWith(client);

    const list = renderHook(() => useCategories({ page: 1, per_page: 100, kind: "income" }), { wrapper });
    await waitFor(() => expect(list.result.current.isSuccess).toBe(true));
    expect(query).toBe("?page=1&per_page=100&kind=income");

    await registerCategory({ name: "Luz", kind: "expense" });
    await expect(renameCategory("c1", "Luz")).resolves.toMatchObject({ name: "Luz" });
    await removeCategory("c1");
    expect(bodies).toEqual([{ name: "Luz", kind: "expense" }, { name: "Luz" }]);

    const register = renderHook(() => useRegisterCategory(), { wrapper });
    await register.result.current.mutateAsync({ name: "Luz", kind: "expense" });
    expect(invalidatedKeys(invalidate)).toEqual([categoryKeys.lists(), categoryReportKeys.all]);

    invalidate.mockClear();
    const rename = renderHook(() => useRenameCategory(), { wrapper });
    await rename.result.current.mutateAsync({ id: "c1", name: "Luz" });
    expect(invalidatedKeys(invalidate)).toEqual([
      categoryKeys.lists(),
      categoryReportKeys.all,
      transactionKeys.lists(),
      titleKeys.all,
    ]);

    invalidate.mockClear();
    const remove = renderHook(() => useRemoveCategory(), { wrapper });
    await remove.result.current.mutateAsync("c1");
    expect(invalidatedKeys(invalidate)).toEqual([categoryKeys.lists(), categoryReportKeys.all]);
  });

  it("reads the report with both dates", async () => {
    let query = "";
    server.use(
      http.get("/finance/reports/categories", ({ request, response }) => {
        query = new URL(request.url).search;
        return response(200).json({ data: [aReportLine()] });
      }),
    );
    await expect(fetchCategoryReport({ from: "2026-10-01", to: "2026-10-31" })).resolves.toEqual([
      aReportLine(),
    ]);
    expect(query).toBe("?from=2026-10-01&to=2026-10-31");

    const report = renderHook(() => useCategoryReport({ from: "2026-10-01", to: "2026-10-31" }), {
      wrapper: wrapperWith(),
    });
    await waitFor(() => expect(report.result.current.data).toHaveLength(1));
  });
});

describe("settings api", () => {
  it("reads and changes the settings, and counts the waiting withdrawals", async () => {
    let withdrawalQuery = "";
    const bodies: unknown[] = [];
    server.use(
      http.get("/finance/settings", ({ response }) =>
        response(200).json({ data: someSettings({ drying_cleaning_fee_per_sack: null }) }),
      ),
      http.patch("/finance/settings", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: someSettings() });
      }),
      http.get("/withdrawals", ({ request, response }) => {
        withdrawalQuery = new URL(request.url).search;
        return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 4 } });
      }),
    );
    const client = createTestQueryClient();
    const invalidate = vi.spyOn(client, "invalidateQueries");
    const wrapper = wrapperWith(client);

    const settings = renderHook(() => useFinanceSettings(), { wrapper });
    await waitFor(() => expect(settings.result.current.data?.drying_cleaning_fee_per_sack).toBeNull());
    const count = renderHook(() => usePendingWithdrawalCount(), { wrapper });
    await waitFor(() => expect(count.result.current.data).toBe(4));
    expect(withdrawalQuery).toBe("?status=pending&page=1&per_page=1");
    await expect(countWithdrawals({ status: "pending", per_page: 1 })).resolves.toBe(4);

    await updateFinanceSettings({ withdrawal_markup_per_sack: 1_200 });
    const update = renderHook(() => useUpdateFinanceSettings(), { wrapper });
    await update.result.current.mutateAsync({ drying_cleaning_fee_per_sack: 300 });
    expect(bodies).toEqual([{ withdrawal_markup_per_sack: 1_200 }, { drying_cleaning_fee_per_sack: 300 }]);
    expect(client.getQueryData(financeSettingsKeys.detail())).toEqual(someSettings());
    expect(invalidatedKeys(invalidate)).toEqual([withdrawalKeys.all, titleKeys.all, receivingCapacityKeys.all, harvestPositionKeys.all]);
  });
});
