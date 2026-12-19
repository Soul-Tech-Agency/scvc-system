import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import { partnerKeys } from "@/lib/records/partners";
import { aPartner, aPartnerDetail, aPartnerListItem, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import {
  usePartner,
  usePartners,
  useRegisterPartner,
  useRemovePartner,
  useUpdatePartner,
} from "./partners";

function setup() {
  const queryClient = createTestQueryClient();
  function wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  }
  return { queryClient, wrapper };
}

const pickerKey = partnerKeys.list({ search: "jo", per_page: 20 }, { companyId: "c1" });

describe("partner hooks", () => {
  it("lists the partners with the search and the type", async () => {
    let query: string | null = null;
    server.use(
      http.get("/partners", ({ request, response }) => {
        query = new URL(request.url).search;
        return response(200).json(pageOf([aPartnerListItem()], 20));
      }),
    );
    const { wrapper } = setup();

    const { result } = renderHook(
      () => usePartners({ page: 1, per_page: 20, search: "joao", type: "producer" }),
      { wrapper },
    );

    await waitFor(() => expect(result.current.data?.data).toHaveLength(1));
    expect(query).toBe("?page=1&per_page=20&search=joao&type=producer");
  });

  it("reads one partner", async () => {
    server.use(
      http.get("/partners/{id}", ({ params, response }) =>
        response(200).json({ data: aPartnerDetail({ id: params.id }) }),
      ),
    );
    const { wrapper } = setup();

    const { result } = renderHook(() => usePartner("p7"), { wrapper });

    await waitFor(() => expect(result.current.data?.id).toBe("p7"));
  });

  it("registers a partner and refreshes every partner list, the pickers' included", async () => {
    let sent: unknown = null;
    server.use(
      http.post("/partners", async ({ request, response }) => {
        sent = await request.json();
        return response(201).json({ data: aPartner() });
      }),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(pickerKey, pageOf([aPartner()]));

    const { result } = renderHook(() => useRegisterPartner(), { wrapper });
    const body = {
      name: "João da Silva",
      document: "52998224725",
      phone: "+5514999992222",
      types: ["producer" as const],
    };
    await act(() => result.current.mutateAsync(body));

    expect(sent).toEqual(body);
    expect(queryClient.getQueryState(pickerKey)?.isInvalidated).toBe(true);
  });

  it("refreshes the member's permissions when a write answers 403", async () => {
    const forbidden = errorBody("forbidden", "Você não tem permissão para esta ação.");
    server.use(
      http.post("/partners", ({ response }) => response(403).json(forbidden)),
      http.patch("/partners/{id}", ({ response }) => response(403).json(forbidden)),
    );
    const { queryClient, wrapper } = setup();
    const register = renderHook(() => useRegisterPartner(), { wrapper });
    const update = renderHook(() => useUpdatePartner("p1"), { wrapper });

    for (const write of [
      () => register.result.current.mutateAsync({ name: "A", document: "52998224725", phone: "+5514999992222", types: ["customer"] }),
      () => update.result.current.mutateAsync({ name: "B" }),
    ]) {
      queryClient.setQueryData(companyKeys.detail("c1"), { id: "c1" });
      await act(async () => {
        await write().catch(() => undefined);
      });
      expect(queryClient.getQueryState(companyKeys.detail("c1"))?.isInvalidated).toBe(true);
    }
  });

  it("updates a partner, keeps the answer as its detail, and refreshes the lists", async () => {
    server.use(
      http.patch("/partners/{id}", ({ response }) =>
        response(200).json({ data: aPartner({ id: "p1", name: "João S." }) }),
      ),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(pickerKey, pageOf([aPartner()]));

    const { result } = renderHook(() => useUpdatePartner("p1"), { wrapper });
    await act(() => result.current.mutateAsync({ name: "João S." }));

    expect(queryClient.getQueryData(partnerKeys.detail("p1"))).toMatchObject({ name: "João S." });
    expect(queryClient.getQueryState(pickerKey)?.isInvalidated).toBe(true);
  });

  it("removes a partner and refreshes the lists, also when it was already gone", async () => {
    let gone = false;
    server.use(
      http.delete("/partners/{id}", ({ response }) => {
        if (gone) return response(404).json(errorBody("not_found", "Registro não encontrado."));
        gone = true;
        return response(200).json({ data: aPartner({ deleted_at: "2026-10-15T10:00:00Z" }) });
      }),
    );
    const { queryClient, wrapper } = setup();
    const { result } = renderHook(() => useRemovePartner(), { wrapper });

    for (let attempt = 0; attempt < 2; attempt += 1) {
      queryClient.setQueryData(pickerKey, pageOf([aPartner()]));
      await act(async () => {
        await result.current.mutateAsync("p1").catch(() => undefined);
      });
      await waitFor(() => expect(queryClient.getQueryState(pickerKey)?.isInvalidated).toBe(true));
    }
  });
});
