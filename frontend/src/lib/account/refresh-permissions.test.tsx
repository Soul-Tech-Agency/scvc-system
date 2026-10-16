import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { ApiError, networkError } from "@/lib/api/api-error";

import { accountKeys, companyKeys } from "./keys";
import {
  isForbidden,
  refreshPermissionsOnForbidden,
  useRefreshPermissionsOnForbidden,
} from "./refresh-permissions";

const forbidden = new ApiError({ status: 403, code: "forbidden", message: "Você não tem permissão para esta ação." });

describe("refreshPermissionsOnForbidden", () => {
  it("reads the member's permissions again after a 403", () => {
    const queryClient = new QueryClient();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");

    refreshPermissionsOnForbidden(queryClient, forbidden);

    expect(invalidate).toHaveBeenCalledExactlyOnceWith({ queryKey: companyKeys.all });
  });

  it.each([
    ["a 404", new ApiError({ status: 404, code: "not_found", message: "Registro não encontrado." })],
    ["a 422", new ApiError({ status: 422, code: "invalid", message: "Informe o nome." })],
    ["a network failure", networkError()],
    ["an error that is not from the API", new Error("boom")],
  ])("leaves the permissions alone after %s", (_name, error) => {
    const queryClient = new QueryClient();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");

    refreshPermissionsOnForbidden(queryClient, error);

    expect(invalidate).not.toHaveBeenCalled();
  });

  it("marks the company stale and nothing of the account", async () => {
    const queryClient = new QueryClient();
    queryClient.setQueryData(companyKeys.detail("c1"), { id: "c1" });
    queryClient.setQueryData(accountKeys.me(), { id: "u1" });

    refreshPermissionsOnForbidden(queryClient, forbidden);

    expect(queryClient.getQueryState(companyKeys.detail("c1"))?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(accountKeys.me())?.isInvalidated).toBe(false);
  });
});

describe("useRefreshPermissionsOnForbidden", () => {
  it("uses the app's query client", () => {
    const queryClient = new QueryClient();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
    );
    const { result } = renderHook(() => useRefreshPermissionsOnForbidden(), { wrapper });

    result.current(forbidden);

    expect(invalidate).toHaveBeenCalledExactlyOnceWith({ queryKey: companyKeys.all });
  });
});

describe("isForbidden", () => {
  it("is a 403 from the API only", () => {
    expect(isForbidden(forbidden)).toBe(true);
    expect(isForbidden(new ApiError({ status: 401, code: "unauthenticated", message: "x" }))).toBe(false);
    expect(isForbidden(new Error("x"))).toBe(false);
  });
});
