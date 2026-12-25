import createClient, { type Middleware } from "openapi-fetch";

import { getActiveCompanyId, timesSessionWasLeft } from "@/lib/active-company";
import {
  blocksRequestsFrom,
  isSessionGateClosed,
  openSessionGate,
} from "@/lib/session-gate";

import {
  ApiError,
  INTERNAL_ERROR_MESSAGE,
  apiErrorFromResponse,
  networkError,
  sessionEndedError,
} from "./api-error";
import type { paths } from "./schema";

export const COMPANY_HEADER = "X-Company-Id";

export function companyHeaders(companyId: string | undefined): { [COMPANY_HEADER]: string } | undefined {
  return companyId ? { [COMPANY_HEADER]: companyId } : undefined;
}

function isAbort(error: unknown): boolean {
  return (
    typeof error === "object" &&
    error !== null &&
    "name" in error &&
    error.name === "AbortError"
  );
}

function currentPathname(): string {
  return typeof window === "undefined" ? "/" : window.location.pathname;
}

const writes = new WeakMap<Request, number>();

function wasSignedOutSince(request: Request): boolean {
  const timesLeft = writes.get(request);
  return timesLeft !== undefined && timesLeft !== timesSessionWasLeft();
}

const noAnswer = () => new Promise<never>(() => {});

export const apiMiddleware: Middleware = {
  onRequest({ request, schemaPath }) {
    if (isSessionGateClosed()) {
      if (blocksRequestsFrom(currentPathname())) throw sessionEndedError();
      openSessionGate();
    }
    const companyId = getActiveCompanyId();
    if (companyId && !request.headers.has(COMPANY_HEADER)) {
      request.headers.set(COMPANY_HEADER, companyId);
    }
    if (request.method !== "GET" && !schemaPath.startsWith("/auth/")) writes.set(request, timesSessionWasLeft());
    return request;
  },
  async onResponse({ request, response }) {
    if (wasSignedOutSince(request)) return noAnswer();
    if (!response.ok) {
      throw await apiErrorFromResponse(response);
    }
    return response;
  },
  onError({ request, error }) {
    if (isAbort(error)) return;
    if (wasSignedOutSince(request)) return noAnswer();
    return networkError();
  },
};

export function createApiClient<TPaths extends object = paths>(baseUrl: string) {
  const client = createClient<TPaths>({ baseUrl, credentials: "include" });
  client.use(apiMiddleware);
  return client;
}

export const API_BASE_URL = process.env.NEXT_PUBLIC_API_URL ?? "";

export const api = createApiClient(API_BASE_URL);

export function apiUrl(path: string): string {
  return `${API_BASE_URL}${path}`;
}

export function dataOf<T>(result: { data?: T }): T {
  if (result.data === undefined) {
    throw new ApiError({ status: 500, code: "internal", message: INTERNAL_ERROR_MESSAGE });
  }
  return result.data;
}
