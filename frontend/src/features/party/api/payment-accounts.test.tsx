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

describe("payment account hooks", () => {
  it("lists a partner's accounts in one page of 100", async () => {
    let search = "";
    server.use(
      http.get("/partners/{id}/payment-accounts", ({ request, params, response }) => {
        search = `${params.id}${new URL(request.url).search}`;
        return response(200).json(pageOf([aPixAccount(), aBankAccount()]));
      }),
    );
    const { wrapper } = setup();

    const { result } = renderHook(() => usePaymentAccounts(PARTNER_ID), { wrapper });

    await waitFor(() => expect(result.current.data).toHaveLength(2));
    expect(search).toBe(`${PARTNER_ID}?page=1&per_page=100`);
  });

  it("reads one account", async () => {
    server.use(
      http.get("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(200).json({ data: aBankAccount() }),
      ),
    );
    const { wrapper } = setup();

    const { result } = renderHook(() => usePaymentAccount(PARTNER_ID, aBankAccount().id), { wrapper });

    await waitFor(() => expect(result.current.data?.method).toBe("bank_account"));
  });

  it("registers an account and invalidates the partner's list", async () => {
    let body: unknown = null;
    server.use(
      http.post("/partners/{id}/payment-accounts", async ({ request, response }) => {
        body = await request.json();
        return response(201).json({ data: aPixAccount() });
      }),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(paymentAccountKeys.list(PARTNER_ID), []);

    const { result } = renderHook(() => useRegisterPaymentAccount(PARTNER_ID), { wrapper });
    await act(() => result.current.mutateAsync({ method: "cash" }));

    expect(body).toEqual({ method: "cash" });
    expect(isInvalidated(queryClient, paymentAccountKeys.list(PARTNER_ID))).toBe(true);
  });

  it("updates an account, keeps it in the cache, and invalidates the list and the other accounts", async () => {
    server.use(
      http.patch("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(200).json({ data: aBankAccount({ primary: true }) }),
      ),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(paymentAccountKeys.list(PARTNER_ID), [aPixAccount(), aBankAccount()]);
    queryClient.setQueryData(paymentAccountKeys.detail(PARTNER_ID, aPixAccount().id), aPixAccount());

    const { result } = renderHook(() => useUpdatePaymentAccount(PARTNER_ID), { wrapper });
    await act(() =>
      result.current.mutateAsync({ accountId: aBankAccount().id, body: { primary: true } }),
    );

    expect(isInvalidated(queryClient, paymentAccountKeys.list(PARTNER_ID))).toBe(true);
    expect(isInvalidated(queryClient, paymentAccountKeys.detail(PARTNER_ID, aPixAccount().id))).toBe(true);
    expect(
      queryClient.getQueryData(paymentAccountKeys.detail(PARTNER_ID, aBankAccount().id)),
    ).toMatchObject({ primary: true });
  });

  it("reads the list again when a removal is refused for the principal", async () => {
    server.use(
      http.delete("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(422).json(
          errorBody(
            "primary_payment_account",
            "Esta é a conta principal. Escolha outra conta principal antes de removê-la.",
          ),
        ),
      ),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(paymentAccountKeys.list(PARTNER_ID), [aPixAccount(), aBankAccount()]);

    const { result } = renderHook(() => useRemovePaymentAccount(PARTNER_ID), { wrapper });
    await act(() => result.current.mutateAsync(aPixAccount().id).catch(() => undefined));

    await waitFor(() =>
      expect(isInvalidated(queryClient, paymentAccountKeys.list(PARTNER_ID))).toBe(true),
    );
  });

  it("refreshes the permissions on a 403", async () => {
    server.use(
      http.delete("/partners/{id}/payment-accounts/{account_id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para fazer isso.")),
      ),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(companyKeys.all, []);

    const { result } = renderHook(() => useRemovePaymentAccount(PARTNER_ID), { wrapper });
    await act(() => result.current.mutateAsync(aPixAccount().id).catch(() => undefined));

    expect(isInvalidated(queryClient, companyKeys.all)).toBe(true);
  });
});
