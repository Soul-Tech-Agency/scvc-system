import { API_BASE_URL, createApiClient, dataOf } from "@/lib/api/client";

import type { PageBody, Wrapped } from "./paths";
import type { FormsPaths } from "./paths";
import type { Page } from "./types";

export const formsApi = createApiClient<FormsPaths>(API_BASE_URL);

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function unwrap<T>(result: { data?: Wrapped<T> }): T {
  const body = dataOf(result);
  if (isRecord(body) && "data" in body && Object.keys(body).length === 1) return body.data as T;
  return body as T;
}

export function unwrapPage<T>(result: { data?: PageBody<T> }): Page<T> {
  const body = dataOf(result);
  if ("items" in body) return body;
  return { items: body.data, total: body.meta.total, page: body.meta.page, per_page: body.meta.per_page };
}
