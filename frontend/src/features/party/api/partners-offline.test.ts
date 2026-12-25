import { onlineManager } from "@tanstack/react-query";
import { HttpResponse } from "msw";
import { afterEach, expect, it, vi } from "vitest";

import { isNetworkError } from "@/lib/api/api-error";
import { createQueryClient } from "@/lib/query-client";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { findSameNamePartners } from "./partners";

afterEach(() => onlineManager.setOnline(true));

it("does not hold the registration of a partner until the connection returns", async () => {
  server.use(http.get("/partners", () => HttpResponse.error()));
  const client = createQueryClient({ onUnauthenticated: vi.fn() });
  client.setDefaultOptions({ ...client.getDefaultOptions(), queries: { retry: false } });
  onlineManager.setOnline(false);

  const error: unknown = await findSameNamePartners(client, "Ana").catch((reason: unknown) => reason);

  expect(isNetworkError(error)).toBe(true);
});
