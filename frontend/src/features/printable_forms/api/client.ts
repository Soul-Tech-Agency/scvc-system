import { api, dataOf } from "@/lib/api/client";

import type { Page } from "./types";

export const formsApi = api;

export function body<T>(result: { data?: { data: unknown } }): T {
  return dataOf(result).data as T;
}

export function page<T>(result: { data?: { data: unknown[]; meta: { total: number; page: number; per_page: number } } }): Page<T> {
  const value = dataOf(result);
  return { items: value.data as T[], total: value.meta.total, page: value.meta.page, per_page: value.meta.per_page };
}

export type WireObject = Record<string, never>;

export function wire<T>(value: unknown): T {
  return value as T;
}
