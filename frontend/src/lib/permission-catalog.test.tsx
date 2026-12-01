import { QueryClientProvider } from "@tanstack/react-query";
import { renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import type { CompanyKind } from "@/lib/navigation";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { fetchPermissionCatalog, usePermissionCatalog } from "./permission-catalog";

const CATALOG = ["partner:read", "member:create", "ticket:read", "scale:update", "movement:read"];

function inCompany(kind: CompanyKind | null) {
  const queryClient = createTestQueryClient();
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={queryClient}>
        {kind ? (
          <ActiveCompanyProvider
            value={{
              company: aCompany({ kind }),
              membership: { member_id: "m1", role: "owner", permissions: [] },
            }}
          >
            {children}
          </ActiveCompanyProvider>
        ) : (
          children
        )}
      </QueryClientProvider>
    );
  };
}

describe("permission catalog", () => {
  it("reads the codes of GET /permissions", async () => {
    server.use(http.get("/permissions", ({ response }) => response(200).json({ data: CATALOG, implied: {}, not_configured: [] })));

    expect(await fetchPermissionCatalog()).toEqual({ data: CATALOG, implied: {}, not_configured: [] });
  });

  it("hides from a farm the permissions of the scale, a module farms do not have (Q66)", async () => {
    server.use(http.get("/permissions", ({ response }) => response(200).json({ data: CATALOG, implied: {}, not_configured: [] })));

    const { result } = renderHook(() => usePermissionCatalog(), { wrapper: inCompany("farm") });

    await waitFor(() => expect(result.current.data?.data).toEqual(["partner:read", "member:create", "movement:read"]));
  });

  it("keeps every permission for a grain merchant", async () => {
    server.use(http.get("/permissions", ({ response }) => response(200).json({ data: CATALOG, implied: {}, not_configured: [] })));

    const { result } = renderHook(() => usePermissionCatalog(), {
      wrapper: inCompany("grain_merchant"),
    });

    await waitFor(() => expect(result.current.data?.data).toEqual(CATALOG));
  });

  it("follows the kind it is given, and the whole catalog without a company", async () => {
    server.use(http.get("/permissions", ({ response }) => response(200).json({ data: CATALOG, implied: {}, not_configured: [] })));

    const given = renderHook(() => usePermissionCatalog("farm"), { wrapper: inCompany(null) });
    const whole = renderHook(() => usePermissionCatalog(), { wrapper: inCompany(null) });

    await waitFor(() => expect(given.result.current.data?.data).toHaveLength(3));
    await waitFor(() => expect(whole.result.current.data?.data).toEqual(CATALOG));
  });

  it("passes the implied map and the not-configured codes through, filtering only the codes", async () => {
    server.use(
      http.get("/permissions", ({ response }) =>
        response(200).json({
          data: [...CATALOG, "camera:read", "camera:watch"],
          implied: { "camera:watch": ["camera:read"] },
          not_configured: ["camera:read", "camera:watch"],
        }),
      ),
    );

    const { result } = renderHook(() => usePermissionCatalog(), { wrapper: inCompany("farm") });

    await waitFor(() =>
      expect(result.current.data).toEqual({
        data: ["partner:read", "member:create", "movement:read", "camera:read", "camera:watch"],
        implied: { "camera:watch": ["camera:read"] },
        not_configured: ["camera:read", "camera:watch"],
      }),
    );
  });

  it("reads an older answer without the new fields as no implication and nothing unconfigured", async () => {
    server.use(http.get("/permissions", () => Response.json({ data: CATALOG })));

    expect(await fetchPermissionCatalog()).toEqual({ data: CATALOG, implied: {}, not_configured: [] });
  });
});
