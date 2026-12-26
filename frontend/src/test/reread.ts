import type { QueryClient } from "@tanstack/react-query";
import { act } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { expect } from "vitest";

import { errorBody } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";

export async function failTheReread(queryClient: QueryClient, path: string, status = 500) {
  server.use(http.get(`${API_URL}${path}`, () => HttpResponse.json(errorBody("internal", "Erro interno."), { status })));
  await act(() => queryClient.refetchQueries({ type: "active" }));
  expect(queryClient.getQueryCache().findAll({ status: "error" }).filter(({ state }) => state.data !== undefined)).not.toHaveLength(0);
}
