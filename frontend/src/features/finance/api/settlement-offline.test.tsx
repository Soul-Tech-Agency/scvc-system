import { QueryClientProvider, onlineManager } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import { HttpResponse } from "msw";
import type { ReactNode } from "react";
import { afterEach, expect, it, vi } from "vitest";

import { LOST_ANSWER_CODE } from "@/lib/api/register-key";
import { createQueryClient } from "@/lib/query-client";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { TITLE_ID, aSettlement } from "../test/factories";
import { useRegisterSettlement } from "./settlements";

afterEach(() => onlineManager.setOnline(true));

it("fails a payment made without a connection and never sends it when the connection returns", async () => {
  let connected = false;
  let sent = 0;
  server.use(
    http.post("/settlements", ({ response }) => {
      if (!connected) return HttpResponse.error();
      sent += 1;
      return response(201).json({ data: aSettlement() });
    }),
  );
  const client = createQueryClient({ onUnauthenticated: vi.fn() });
  const { result } = renderHook(() => useRegisterSettlement(), {
    wrapper: ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    ),
  });
  act(() => {
    onlineManager.setOnline(false);
    result.current.mutate({
      title_id: TITLE_ID,
      version: 1,
      installment_number: 1,
      account_id: "01960000-0000-7000-8000-000000000001",
      amount: 10_000,
      interest: 0,
      discount: 0,
      settled_on: "2026-10-16",
    });
  });

  await waitFor(() => expect(result.current.isError).toBe(true));
  expect(result.current.error).toMatchObject({ status: 0, code: LOST_ANSWER_CODE });

  connected = true;
  await act(async () => {
    onlineManager.setOnline(true);
    await new Promise((resolve) => setTimeout(resolve, 200));
  });
  expect(sent).toBe(0);
});
