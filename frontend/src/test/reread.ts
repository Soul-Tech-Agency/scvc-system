import type { QueryClient } from "@tanstack/react-query";
import { act } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { expect } from "vitest";

import { errorBody } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";

export async function failTheReread(queryClient: QueryClient, path: string, status = 500, method: "get" | "post" = "get") {
  server.use(http[method](`${API_URL}${path}`, () => HttpResponse.json(errorBody("internal", "Erro interno."), { status })));
  await act(async () => {
    await queryClient.refetchQueries({ type: "active" });
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
  expect(queryClient.getQueryCache().getAll().some(({ state }) => state.status === "error" && state.data !== undefined)).toBe(true);
}
