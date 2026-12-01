import { QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import { aMember, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import {
  memberKeys,
  useMember,
  useMembers,
  useRegisterMember,
  useRemoveMember,
  useUpdateMember,
} from "./members";

function setup() {
  const queryClient = createTestQueryClient();
  function wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
  }
  return { queryClient, wrapper };
}

const record = {
  id: "m9",
  user_id: "u9",
  role: "restricted" as const,
  permissions: ["ticket:read"],
  effective_permissions: ["ticket:read"],
  created_at: "2026-10-14T10:00:00Z",
  deleted_at: null,
};

describe("member hooks", () => {
  it("lists the members of a page, with name, e-mail, and phone", async () => {
    let query: string | null = null;
    server.use(
      http.get("/members", ({ request, response }) => {
        query = new URL(request.url).search;
        return response(200).json(pageOf([aMember()], 20));
      }),
    );
    const { wrapper } = setup();

    const { result } = renderHook(() => useMembers({ page: 2, per_page: 20 }), { wrapper });

    await waitFor(() => expect(result.current.data?.data[0]?.name).toBe("Ana Pereira"));
    expect(query).toBe("?page=2&per_page=20");
  });

  it("reads one member", async () => {
    server.use(
      http.get("/members/{id}", ({ params, response }) =>
        response(200).json({ data: aMember({ id: params.id }) }),
      ),
    );
    const { wrapper } = setup();

    const { result } = renderHook(() => useMember("m7"), { wrapper });

    await waitFor(() => expect(result.current.data?.id).toBe("m7"));
  });

  it("adds a member and reads the list again", async () => {
    let sent: unknown = null;
    server.use(
      http.post("/members", async ({ request, response }) => {
        sent = await request.json();
        return response(201).json({ data: record });
      }),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(memberKeys.list({ page: 1, per_page: 20 }), pageOf([aMember()]));

    const { result } = renderHook(() => useRegisterMember(), { wrapper });
    await act(() =>
      result.current.mutateAsync({ contact: "ana@example.com", role: "restricted", permissions: ["ticket:read"] }),
    );

    expect(sent).toEqual({ contact: "ana@example.com", role: "restricted", permissions: ["ticket:read"] });
    expect(queryClient.getQueryState(memberKeys.list({ page: 1, per_page: 20 }))?.isInvalidated).toBe(true);
  });

  it("refreshes the editor's permissions when the API answers 403", async () => {
    server.use(
      http.post("/members", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(companyKeys.detail("c1"), { id: "c1" });

    const { result } = renderHook(() => useRegisterMember(), { wrapper });
    await act(async () => {
      await result.current
        .mutateAsync({ contact: "ana@example.com", role: "owner" })
        .catch(() => undefined);
    });

    expect(queryClient.getQueryState(companyKeys.detail("c1"))?.isInvalidated).toBe(true);
  });

  it("changes a member with only what changed and refreshes the members and the company", async () => {
    let sent: unknown = null;
    server.use(
      http.patch("/members/{id}", async ({ request, response }) => {
        sent = await request.json();
        return response(200).json({ data: record });
      }),
    );
    const { queryClient, wrapper } = setup();
    queryClient.setQueryData(memberKeys.detail("m9"), aMember({ id: "m9" }));
    queryClient.setQueryData(companyKeys.detail("c1"), { id: "c1" });

    const { result } = renderHook(() => useUpdateMember("m9"), { wrapper });
    await act(() => result.current.mutateAsync({ permissions: ["ticket:read"] }));

    expect(sent).toEqual({ permissions: ["ticket:read"] });
    expect(queryClient.getQueryState(memberKeys.detail("m9"))?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(companyKeys.detail("c1"))?.isInvalidated).toBe(true);
  });

  it("removes a member and reads the list again, also after a 409 or a 404", async () => {
    const statuses = [200, 409, 404];
    let call = 0;
    server.use(
      http.delete("/members/{id}", ({ response }) => {
        const status = statuses[call];
        call += 1;
        if (status === 200) return response(200).json({ data: { ...record, deleted_at: "2026-10-15T10:00:00Z" } });
        if (status === 409) {
          return response(409).json(errorBody("conflict", "A companhia foi alterada ao mesmo tempo."));
        }
        return response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );
    const { queryClient, wrapper } = setup();
    const key = memberKeys.list({ page: 1, per_page: 20 });
    const { result } = renderHook(() => useRemoveMember(), { wrapper });

    for (let attempt = 0; attempt < 3; attempt += 1) {
      queryClient.setQueryData(key, pageOf([aMember()]));
      await act(async () => {
        await result.current.mutateAsync("m9").catch(() => undefined);
      });
      await waitFor(() => expect(queryClient.getQueryState(key)?.isInvalidated).toBe(true));
    }
  });
});
