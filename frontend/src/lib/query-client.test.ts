import { MutationObserver, onlineManager } from "@tanstack/react-query";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ApiError, networkError } from "@/lib/api/api-error";

import {
  DEFAULT_STALE_TIME,
  createQueryClient,
  shouldRetry,
} from "./query-client";

function apiError(status: number): ApiError {
  return new ApiError({ status, code: "x", message: "Mensagem." });
}

describe("createQueryClient", () => {
  it("keeps data fresh for 30 seconds", () => {
    const client = createQueryClient({ onUnauthenticated: vi.fn() });

    expect(DEFAULT_STALE_TIME).toBe(30_000);
    expect(client.getDefaultOptions().queries?.staleTime).toBe(30_000);
  });

  it("calls onUnauthenticated when a query gets a 401", async () => {
    const onUnauthenticated = vi.fn();
    const client = createQueryClient({ onUnauthenticated });

    await client
      .fetchQuery({
        queryKey: ["me"],
        queryFn: () => Promise.reject(apiError(401)),
        retry: false,
      })
      .catch(() => undefined);

    expect(onUnauthenticated).toHaveBeenCalledTimes(1);
  });

  it("calls onUnauthenticated when a mutation gets a 401", async () => {
    const onUnauthenticated = vi.fn();
    const client = createQueryClient({ onUnauthenticated });
    const observer = new MutationObserver(client, {
      mutationFn: () => Promise.reject(apiError(401)),
    });

    await observer.mutate().catch(() => undefined);

    expect(onUnauthenticated).toHaveBeenCalledTimes(1);
  });

  it("ignores other errors", async () => {
    const onUnauthenticated = vi.fn();
    const client = createQueryClient({ onUnauthenticated });

    await client
      .fetchQuery({
        queryKey: ["partners"],
        queryFn: () => Promise.reject(apiError(403)),
        retry: false,
      })
      .catch(() => undefined);

    expect(onUnauthenticated).not.toHaveBeenCalled();
  });
});

describe("a write without a connection", () => {
  afterEach(() => onlineManager.setOnline(true));

  it("fails at once and is never sent when the connection returns", async () => {
    const client = createQueryClient({ onUnauthenticated: vi.fn() });
    client.mount();
    let connected = false;
    const mutationFn = vi.fn(() => (connected ? Promise.resolve("saved") : Promise.reject(networkError())));
    const observer = new MutationObserver(client, { mutationFn });
    onlineManager.setOnline(false);
    const failed = vi.fn();
    void observer.mutate().catch(failed);

    await vi.waitFor(() => expect(failed).toHaveBeenCalledTimes(1));
    expect(observer.getCurrentResult()).toMatchObject({ status: "error", isPaused: false });

    connected = true;
    onlineManager.setOnline(true);
    await client.resumePausedMutations();
    expect(mutationFn).toHaveBeenCalledTimes(1);
    client.unmount();
  });
});

describe("shouldRetry", () => {
  it("never retries a 4xx", () => {
    expect(shouldRetry(0, apiError(400))).toBe(false);
    expect(shouldRetry(0, apiError(404))).toBe(false);
    expect(shouldRetry(0, apiError(422))).toBe(false);
  });

  it("retries server and network errors twice", () => {
    expect(shouldRetry(0, apiError(500))).toBe(true);
    expect(shouldRetry(1, networkError())).toBe(true);
    expect(shouldRetry(2, apiError(500))).toBe(false);
  });
});

describe("retry policy", () => {
  it("does not retry a 429 or a 409", () => {
    expect(shouldRetry(0, apiError(429))).toBe(false);
    expect(shouldRetry(0, apiError(409))).toBe(false);
  });

  it("retries a 502 and a 503", () => {
    expect(shouldRetry(0, apiError(502))).toBe(true);
    expect(shouldRetry(1, apiError(503))).toBe(true);
  });

  it("does not retry an error that did not come from the API", () => {
    expect(shouldRetry(0, new TypeError("data.items is undefined"))).toBe(false);
  });

  it("does not retry a 401, which sends the person to sign in", () => {
    expect(shouldRetry(0, apiError(401))).toBe(false);
  });

  it("retries a network failure, which has status 0, and gives up after two retries", () => {
    expect(shouldRetry(0, networkError())).toBe(true);
    expect(shouldRetry(1, networkError())).toBe(true);
    expect(shouldRetry(2, networkError())).toBe(false);
  });

  it("retries a failing query twice and asks the API three times in all", async () => {
    const client = createQueryClient({ onUnauthenticated: vi.fn() });
    client.setDefaultOptions({
      queries: { ...client.getDefaultOptions().queries, retryDelay: 0 },
    });
    const queryFn = vi.fn(() => Promise.reject(apiError(500)));

    await client.fetchQuery({ queryKey: ["partners"], queryFn }).catch(() => undefined);

    expect(queryFn).toHaveBeenCalledTimes(3);
  });

  it("asks the API once when the answer is a 404", async () => {
    const client = createQueryClient({ onUnauthenticated: vi.fn() });
    client.setDefaultOptions({
      queries: { ...client.getDefaultOptions().queries, retryDelay: 0 },
    });
    const queryFn = vi.fn(() => Promise.reject(apiError(404)));

    await client.fetchQuery({ queryKey: ["partner", "1"], queryFn }).catch(() => undefined);

    expect(queryFn).toHaveBeenCalledTimes(1);
  });

  it("never retries a mutation", async () => {
    const client = createQueryClient({ onUnauthenticated: vi.fn() });
    const mutationFn = vi.fn(() => Promise.reject(apiError(500)));
    const observer = new MutationObserver(client, { mutationFn });

    await observer.mutate().catch(() => undefined);

    expect(mutationFn).toHaveBeenCalledTimes(1);
  });
});

describe("createQueryClient and company_required", () => {
  it("asks for a company when a query answers 400 company_required", async () => {
    const onCompanyRequired = vi.fn();
    const onUnauthenticated = vi.fn();
    const client = createQueryClient({ onUnauthenticated, onCompanyRequired });

    await client
      .fetchQuery({
        queryKey: ["partners"],
        queryFn: () =>
          Promise.reject(
            new ApiError({ status: 400, code: "company_required", message: "Escolha a companhia." }),
          ),
        retry: false,
      })
      .catch(() => undefined);

    expect(onCompanyRequired).toHaveBeenCalledTimes(1);
    expect(onUnauthenticated).not.toHaveBeenCalled();
  });
});
