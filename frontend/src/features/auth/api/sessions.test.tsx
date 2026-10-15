import { waitFor } from "@testing-library/react";
import { renderHook } from "@testing-library/react";
import { QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";

import { aSession, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { createTestQueryClient } from "@/test/render";

import { createSession, removeAllSessions, useRemoveSession, useSessions } from "./sessions";
import { requestCode } from "./codes";

function wrapperWith(client = createTestQueryClient()) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
}

describe("auth sessions api", () => {
  it("asks for a code with the contact", async () => {
    let body: unknown = null;
    server.use(
      http.post("/auth/codes", async ({ request, response }) => {
        body = await request.json();
        return response(202).json({ data: { status: "accepted" } });
      }),
    );

    await requestCode("+5514999991111");

    expect(body).toEqual({ contact: "+5514999991111" });
  });

  it("creates a session with the contact and the code (201)", async () => {
    server.use(
      http.post("/auth/sessions", ({ response }) => response(201).json({ data: aSession() })),
    );

    await expect(createSession({ contact: "ana@fazenda.com.br", code: "012345" })).resolves.toMatchObject({
      current: true,
    });
  });

  it("turns a wrong code into an ApiError with invalid_code", async () => {
    server.use(
      http.post("/auth/sessions", ({ response }) =>
        response(422).json(
          errorBody("invalid_code", "Código incorreto ou vencido. Confira os números ou peça um novo código."),
        ),
      ),
    );

    await expect(createSession({ contact: "ana@fazenda.com.br", code: "000000" })).rejects.toMatchObject({
      status: 422,
      code: "invalid_code",
    });
  });

  it("lists 100 sessions per page", async () => {
    let query = "";
    server.use(
      http.get("/auth/sessions", ({ request, response }) => {
        query = new URL(request.url).search;
        return response(200).json(pageOf([aSession()]));
      }),
    );

    const { result } = renderHook(() => useSessions(2), { wrapper: wrapperWith() });

    await waitFor(() => expect(result.current.data?.data).toHaveLength(1));
    expect(query).toBe("?page=2&per_page=100");
  });

  it("refreshes the list after ending a session", async () => {
    let lists = 0;
    server.use(
      http.get("/auth/sessions", ({ response }) => {
        lists += 1;
        return response(200).json(pageOf([aSession()]));
      }),
      http.delete("/auth/sessions/{id}", ({ response }) =>
        response(200).json({ data: aSession({ current: false }) }),
      ),
    );
    const wrapper = wrapperWith();
    const list = renderHook(() => useSessions(1), { wrapper });
    await waitFor(() => expect(lists).toBe(1));
    const remove = renderHook(() => useRemoveSession(), { wrapper });

    await remove.result.current.mutateAsync("other");

    await waitFor(() => expect(lists).toBe(2));
    list.unmount();
  });

  it("ends every session", async () => {
    let ended = false;
    server.use(
      http.delete("/auth/sessions", ({ response }) => {
        ended = true;
        return response(200).json({ data: [] });
      }),
    );

    await removeAllSessions();

    expect(ended).toBe(true);
  });
});
