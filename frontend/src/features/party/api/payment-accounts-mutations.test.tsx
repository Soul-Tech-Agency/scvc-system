import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import { errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { PARTNER_ID, aBankAccount, aPixAccount } from "../test/payment-accounts";
import {
  paymentAccountKeys,
  usePaymentAccount,
  usePaymentAccounts,
  useRegisterPaymentAccount,
  useRemovePaymentAccount,
  useUpdatePaymentAccount,
} from "./payment-accounts";

function setup() {
  const queryClient = createTestQueryClient();
  function wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  }
  return { queryClient, wrapper };
}

function isInvalidated(queryClient: ReturnType<typeof setup>["queryClient"], key: readonly unknown[]) {
  return queryClient.getQueryState(key)?.isInvalidated ?? false;
}

describe("payment account hooks, removing", () => {
  it("invalidates the list and marks the other accounts as old after a removal", async () => {
    server.use(
      http.delete("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(200).json({ data: aBankAccount({ deleted_at: "2026-10-17T12:00:00Z" }) }),
      ),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(paymentAccountKeys.list(PARTNER_ID), [aPixAccount(), aBankAccount()]);
    queryClient.setQueryData(paymentAccountKeys.detail(PARTNER_ID, aPixAccount().id), aPixAccount());

    const { result } = renderHook(() => useRemovePaymentAccount(PARTNER_ID), { wrapper });
    await act(() => result.current.mutateAsync(aBankAccount().id));

    expect(isInvalidated(queryClient, paymentAccountKeys.list(PARTNER_ID))).toBe(true);
    expect(isInvalidated(queryClient, paymentAccountKeys.detail(PARTNER_ID, aPixAccount().id))).toBe(true);
  });

  it("reads the list again when the account to remove is already gone", async () => {
    server.use(
      http.delete("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(paymentAccountKeys.list(PARTNER_ID), [aPixAccount(), aBankAccount()]);

    const { result } = renderHook(() => useRemovePaymentAccount(PARTNER_ID), { wrapper });
    await act(() => result.current.mutateAsync(aBankAccount().id).catch(() => undefined));

    await waitFor(() =>
      expect(isInvalidated(queryClient, paymentAccountKeys.list(PARTNER_ID))).toBe(true),
    );
  });
});

describe("payment account hooks, updating and registering", () => {
  it("reads the list again after a conflict, and not after a field error", async () => {
    let answer = errorBody("conflict", "Outra pessoa mudou este registro. Atualize e tente de novo.");
    let status = 409;
    server.use(
      http.patch("/partners/{id}/payment-accounts/{account_id}", () =>
        Response.json(answer, { status }),
      ),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(paymentAccountKeys.list(PARTNER_ID), [aPixAccount(), aBankAccount()]);
    const { result } = renderHook(() => useUpdatePaymentAccount(PARTNER_ID), { wrapper });

    await act(() =>
      result.current
        .mutateAsync({ accountId: aBankAccount().id, body: { primary: true } })
        .catch(() => undefined),
    );
    await waitFor(() =>
      expect(isInvalidated(queryClient, paymentAccountKeys.list(PARTNER_ID))).toBe(true),
    );

    queryClient.setQueryData(paymentAccountKeys.list(PARTNER_ID), [aPixAccount(), aBankAccount()]);
    answer = errorBody("invalid", "Informe o nome e o CPF ou CNPJ do titular.", "holder");
    status = 422;
    await act(() =>
      result.current
        .mutateAsync({ accountId: aBankAccount().id, body: { holder: { name: "Maria" } } })
        .catch(() => undefined),
    );

    expect(isInvalidated(queryClient, paymentAccountKeys.list(PARTNER_ID))).toBe(false);
  });

  it("refreshes the permissions when an update or a registration is refused with 403", async () => {
    server.use(
      http.patch("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
      http.post("/partners/{id}/payment-accounts", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const update = setup();
    update.queryClient.setQueryData(companyKeys.all, []);
    const updating = renderHook(() => useUpdatePaymentAccount(PARTNER_ID), { wrapper: update.wrapper });
    await act(() =>
      updating.result.current
        .mutateAsync({ accountId: aBankAccount().id, body: { primary: true } })
        .catch(() => undefined),
    );
    expect(isInvalidated(update.queryClient, companyKeys.all)).toBe(true);

    const register = setup();
    register.queryClient.setQueryData(companyKeys.all, []);
    const registering = renderHook(() => useRegisterPaymentAccount(PARTNER_ID), {
      wrapper: register.wrapper,
    });
    await act(() => registering.result.current.mutateAsync({ method: "cash" }).catch(() => undefined));
    expect(isInvalidated(register.queryClient, companyKeys.all)).toBe(true);
  });

  it("sends the body exactly as given, with nothing added to it", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.post("/partners/{id}/payment-accounts", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aPixAccount() });
      }),
      http.patch("/partners/{id}/payment-accounts/{account_id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aPixAccount() });
      }),
    );
    const { wrapper } = setup();
    const register = renderHook(() => useRegisterPaymentAccount(PARTNER_ID), { wrapper });
    const update = renderHook(() => useUpdatePaymentAccount(PARTNER_ID), { wrapper });

    await act(() =>
      register.result.current.mutateAsync({
        method: "pix",
        pix: { key_type: "email", key: "joao@fazenda.com.br" },
      }),
    );
    await act(() =>
      update.result.current.mutateAsync({ accountId: aPixAccount().id, body: { holder: null } }),
    );

    expect(bodies).toEqual([
      { method: "pix", pix: { key_type: "email", key: "joao@fazenda.com.br" } },
      { holder: null },
    ]);
  });
});

describe("payment account hooks, what the cache keeps", () => {
  it("never puts a key, an agency, or an account number in a query key", async () => {
    server.use(
      http.get("/partners/{id}/payment-accounts", ({ response }) =>
        response(200).json(pageOf([aPixAccount(), aBankAccount()])),
      ),
      http.get("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(200).json({ data: aBankAccount() }),
      ),
    );
    const { queryClient, wrapper } = setup();

    const list = renderHook(() => usePaymentAccounts(PARTNER_ID), { wrapper });
    const one = renderHook(() => usePaymentAccount(PARTNER_ID, aBankAccount().id), { wrapper });
    await waitFor(() => expect(list.result.current.data).toHaveLength(2));
    await waitFor(() => expect(one.result.current.data?.method).toBe("bank_account"));

    const keys = queryClient
      .getQueryCache()
      .getAll()
      .map((query) => JSON.stringify(query.queryKey))
      .join(" ");
    expect(keys).toContain(PARTNER_ID);
    for (const secret of ["+5514999991111", "999991111", "0101", "12345-6", "11144477735"]) {
      expect(keys).not.toContain(secret);
    }
  });
});
