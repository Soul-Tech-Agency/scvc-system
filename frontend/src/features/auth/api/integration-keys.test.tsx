import { QueryClientProvider, type QueryClient } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import { permissionCatalogKeys } from "@/lib/permission-catalog";
import { integrationKeyScopeKeys } from "@/lib/integration-key-keys";
import { createQueryClient } from "@/lib/query-client";
import { anIntegrationKey, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { SCALE_KEY_SECRET } from "../test/integration-key-factories";
import {
  fetchIntegrationKey,
  useIntegrationKey,
  useIntegrationKeys,
  useRegisterIntegrationKey,
  useRevokeIntegrationKey,
  useUpdateIntegrationKey,
} from "./integration-keys";
import { integrationKeyKeys } from "./keys";

const scale = anIntegrationKey();

function wrapperWith(client: QueryClient) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
}

function cachedText(client: QueryClient): string {
  return JSON.stringify([
    client.getQueryCache().getAll().map((query) => query.state.data),
    client.getMutationCache().getAll().map((mutation) => mutation.state),
  ]);
}

describe("integration keys api", () => {
  it("lists 100 keys per page", async () => {
    let query = "";
    server.use(
      http.get("/integration-keys", ({ request, response }) => {
        query = new URL(request.url).search;
        return response(200).json(pageOf([scale]));
      }),
    );
    const client = createTestQueryClient();

    const { result } = renderHook(() => useIntegrationKeys(2), { wrapper: wrapperWith(client) });

    await waitFor(() => expect(result.current.data?.data).toEqual([scale]));
    expect(query).toBe("?page=2&per_page=100");
    expect(client.getQueryData(integrationKeyKeys.list(2))).toEqual(pageOf([scale]));
  });

  it("reads one key by id", async () => {
    server.use(
      http.get("/integration-keys/{id}", ({ params, response }) =>
        response(200).json({ data: anIntegrationKey({ id: params.id }) }),
      ),
    );
    const client = createTestQueryClient();

    const { result } = renderHook(() => useIntegrationKey("k2"), { wrapper: wrapperWith(client) });

    await waitFor(() => expect(result.current.data?.id).toBe("k2"));
    expect(client.getQueryData(integrationKeyKeys.detail("k2"))).toMatchObject({ id: "k2" });
  });

  it("turns a revoked key into a 404 not_found", async () => {
    server.use(
      http.get("/integration-keys/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );

    await expect(fetchIntegrationKey("k2")).rejects.toMatchObject({ status: 404, code: "not_found" });
  });

  it("creates a key, returns the full key once, and keeps it out of every cache", async () => {
    let sent: unknown = null;
    server.use(
      http.post("/integration-keys", async ({ request, response }) => {
        sent = await request.json();
        return response(201).json({ data: scale, key: SCALE_KEY_SECRET });
      }),
    );
    const client = createTestQueryClient();
    client.setQueryData(integrationKeyKeys.list(1), pageOf([]));
    client.setQueryData(integrationKeyScopeKeys.names(), []);

    const { result } = renderHook(() => useRegisterIntegrationKey(), {
      wrapper: wrapperWith(client),
    });
    const onKey = vi.fn();
    let saved: unknown = null;
    await act(async () => {
      saved = await result.current.mutateAsync({
        body: { name: "Automação da balança", permissions: ["ticket:create"] },
        onKey,
      });
    });

    expect(sent).toEqual({ name: "Automação da balança", permissions: ["ticket:create"] });
    expect(onKey).toHaveBeenCalledExactlyOnceWith(SCALE_KEY_SECRET, scale);
    expect(saved).toEqual(scale);
    await waitFor(() => expect(result.current.data).toEqual(scale));
    expect(client.getQueryState(integrationKeyKeys.list(1))?.isInvalidated).toBe(true);
    expect(client.getQueryState(integrationKeyScopeKeys.names())?.isInvalidated).toBe(true);
    expect(cachedText(client)).not.toContain("q8ZkR2w1");
    expect(JSON.stringify({ ...window.localStorage })).not.toContain("q8ZkR2w1");
  });

  it("refreshes the member's permissions and the catalog when a create is forbidden", async () => {
    server.use(
      http.post("/integration-keys", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const client = createTestQueryClient();
    client.setQueryData(companyKeys.detail("c1"), { id: "c1" });
    client.setQueryData(permissionCatalogKeys.all, ["ticket:read"]);

    const { result } = renderHook(() => useRegisterIntegrationKey(), {
      wrapper: wrapperWith(client),
    });

    const onKey = vi.fn();
    await act(async () => {
      await expect(
        result.current.mutateAsync({ body: { name: "Leitor", permissions: ["ticket:read"] }, onKey }),
      ).rejects.toMatchObject({ status: 403 });
    });
    expect(onKey).not.toHaveBeenCalled();
    expect(client.getQueryState(companyKeys.detail("c1"))?.isInvalidated).toBe(true);
    expect(client.getQueryState(permissionCatalogKeys.all)?.isInvalidated).toBe(true);
  });

  it.each([
    [401, "unauthenticated", "Sua sessão terminou. Entre de novo para continuar.", "onUnauthenticated"],
    [400, "company_required", "Escolha a companhia para continuar.", "onCompanyRequired"],
  ] as const)(
    "lets the app's shared handling see a %i on create",
    async (status, code, message, handler) => {
      server.use(
        http.post("/integration-keys", ({ response }) =>
          response(status).json(errorBody(code, message)),
        ),
      );
      const handlers = { onUnauthenticated: vi.fn(), onCompanyRequired: vi.fn() };
      const client = createQueryClient(handlers);

      const { result } = renderHook(() => useRegisterIntegrationKey(), {
        wrapper: wrapperWith(client),
      });
      await act(async () => {
        await expect(
          result.current.mutateAsync({
            body: { name: "Leitor", permissions: ["ticket:read"] },
            onKey: vi.fn(),
          }),
        ).rejects.toMatchObject({ status, code });
      });

      expect(handlers[handler]).toHaveBeenCalledTimes(1);
    },
  );

  it("sends only the changed fields and keeps the saved key in the cache", async () => {
    let sent: unknown = null;
    server.use(
      http.patch("/integration-keys/{id}", async ({ request, response }) => {
        sent = await request.json();
        return response(200).json({ data: anIntegrationKey({ name: "Balança 2" }) });
      }),
    );
    const client = createTestQueryClient();
    client.setQueryData(integrationKeyKeys.list(1), pageOf([scale]));
    client.setQueryData(integrationKeyScopeKeys.names(), []);

    const { result } = renderHook(() => useUpdateIntegrationKey(scale.id), {
      wrapper: wrapperWith(client),
    });
    await act(async () => {
      await result.current.mutateAsync({ name: "Balança 2" });
    });
    expect(client.getQueryState(integrationKeyScopeKeys.names())?.isInvalidated).toBe(true);

    expect(sent).toEqual({ name: "Balança 2" });
    expect(client.getQueryData(integrationKeyKeys.detail(scale.id))).toMatchObject({
      name: "Balança 2",
    });
    expect(client.getQueryState(integrationKeyKeys.list(1))?.isInvalidated).toBe(true);
  });

  it("leaves the cached key names alone when only the permissions change", async () => {
    server.use(
      http.patch("/integration-keys/{id}", ({ response }) =>
        response(200).json({ data: anIntegrationKey({ permissions: ["ticket:read"] }) }),
      ),
    );
    const client = createTestQueryClient();
    client.setQueryData(integrationKeyScopeKeys.names(), []);

    const { result } = renderHook(() => useUpdateIntegrationKey(scale.id), {
      wrapper: wrapperWith(client),
    });
    await act(async () => {
      await result.current.mutateAsync({ permissions: ["ticket:read"] });
    });

    expect(client.getQueryState(integrationKeyScopeKeys.names())?.isInvalidated).toBe(false);
  });

  it("scopes every integration key query under the shared integration keys scope", () => {
    expect(integrationKeyKeys.all).toEqual(integrationKeyScopeKeys.all);
    expect(integrationKeyKeys.list(1).slice(0, 1)).toEqual([...integrationKeyScopeKeys.all]);
  });

  it("reads the list again when an update meets a key revoked at the same time", async () => {
    server.use(
      http.patch("/integration-keys/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O registro foi alterado ao mesmo tempo.")),
      ),
    );
    const client = createTestQueryClient();
    client.setQueryData(integrationKeyKeys.list(1), pageOf([scale]));
    client.setQueryData(integrationKeyScopeKeys.names(), []);

    const { result } = renderHook(() => useUpdateIntegrationKey(scale.id), {
      wrapper: wrapperWith(client),
    });
    await act(async () => {
      await expect(result.current.mutateAsync({ permissions: ["ticket:read"] })).rejects.toMatchObject({
        status: 409,
      });
    });

    expect(client.getQueryState(integrationKeyKeys.list(1))?.isInvalidated).toBe(true);
    expect(client.getQueryState(integrationKeyScopeKeys.names())?.isInvalidated).toBe(true);
  });

  it("revokes a key and refreshes the list and the key", async () => {
    let revoked = "";
    server.use(
      http.delete("/integration-keys/{id}", ({ params, response }) => {
        revoked = params.id;
        return response(200).json({ data: anIntegrationKey({ revoked_at: "2026-10-15T12:00:00Z" }) });
      }),
    );
    const client = createTestQueryClient();
    client.setQueryData(integrationKeyKeys.list(1), pageOf([scale]));
    client.setQueryData(integrationKeyKeys.detail(scale.id), scale);
    client.setQueryData(integrationKeyScopeKeys.names(), []);

    const { result } = renderHook(() => useRevokeIntegrationKey(), { wrapper: wrapperWith(client) });
    await act(async () => {
      await result.current.mutateAsync(scale.id);
    });
    expect(client.getQueryState(integrationKeyScopeKeys.names())?.isInvalidated).toBe(true);

    expect(revoked).toBe(scale.id);
    expect(client.getQueryState(integrationKeyKeys.list(1))?.isInvalidated).toBe(true);
    expect(client.getQueryState(integrationKeyKeys.detail(scale.id))?.isInvalidated).toBe(true);
  });

  it.each([
    [404, "not_found", "Registro não encontrado."],
    [409, "conflict", "O registro foi alterado ao mesmo tempo."],
  ])("reads the list again when a revoke answers %i", async (status, code, message) => {
    server.use(
      http.delete("/integration-keys/{id}", ({ response }) =>
        response(status as 404).json(errorBody(code, message)),
      ),
    );
    const client = createTestQueryClient();
    client.setQueryData(integrationKeyKeys.list(1), pageOf([scale]));
    client.setQueryData(integrationKeyScopeKeys.names(), []);

    const { result } = renderHook(() => useRevokeIntegrationKey(), { wrapper: wrapperWith(client) });
    await act(async () => {
      await expect(result.current.mutateAsync(scale.id)).rejects.toMatchObject({ status });
    });

    expect(client.getQueryState(integrationKeyKeys.list(1))?.isInvalidated).toBe(true);
    expect(client.getQueryState(integrationKeyScopeKeys.names())?.isInvalidated).toBe(true);
  });

  it("refreshes the member's permissions when a revoke is forbidden", async () => {
    server.use(
      http.delete("/integration-keys/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const client = createTestQueryClient();
    client.setQueryData(companyKeys.detail("c1"), { id: "c1" });

    const { result } = renderHook(() => useRevokeIntegrationKey(), { wrapper: wrapperWith(client) });
    await act(async () => {
      await expect(result.current.mutateAsync(scale.id)).rejects.toMatchObject({ status: 403 });
    });

    expect(client.getQueryState(companyKeys.detail("c1"))?.isInvalidated).toBe(true);
  });
});
