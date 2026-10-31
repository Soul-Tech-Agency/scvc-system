import { queryOptions, useQuery } from "@tanstack/react-query";

import { isApiError } from "@/lib/api/api-error";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { scaleProgramKeys } from "./keys";

export type ScaleProgramData = components["schemas"]["ScaleProgramData"];

export type ScaleProgram =
  | { status: "not_configured" }
  | { status: "not_published" }
  | { status: "available"; version: string; file: string; url: string; sha256: string };

export const SCALE_PROGRAM_STALE_MS = 5 * 60_000;

export class ScaleProgramShapeError extends Error {
  constructor() {
    super("scale-program answer does not match its type");
    this.name = "ScaleProgramShapeError";
  }
}

export function toScaleProgram(data: ScaleProgramData): ScaleProgram {
  if (data.status !== "available") return { status: data.status };
  const { version, file, url, sha256 } = data;
  if (!version || !file || !url || !sha256) throw new ScaleProgramShapeError();
  return { status: "available", version, file, url, sha256 };
}

export async function fetchScaleProgram(signal?: AbortSignal): Promise<ScaleProgram> {
  return toScaleProgram(dataOf(await api.GET("/scale-program", { signal })).data);
}

export function scaleProgramQueryOptions() {
  return queryOptions({
    queryKey: scaleProgramKeys.all,
    queryFn: ({ signal }) => fetchScaleProgram(signal),
    staleTime: SCALE_PROGRAM_STALE_MS,
    retry: false,
  });
}

export function useScaleProgram() {
  return useQuery(scaleProgramQueryOptions());
}

export function isHandledByTheApp(error: unknown): boolean {
  return isApiError(error) && [400, 401, 403].includes(error.status);
}
