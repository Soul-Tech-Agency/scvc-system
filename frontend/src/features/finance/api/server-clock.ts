import { useQuery } from "@tanstack/react-query";

import { serverClockKeys } from "./keys";

export const SERVER_CLOCK_PATH = "/icons/icon-192.png";
const DATE_HEADER_PRECISION_MS = 1_000;
const REFRESH_MS = 5 * 60_000;

export async function fetchClockOffset(signal?: AbortSignal): Promise<number> {
  const asked = Date.now();
  const response = await fetch(new URL(`${SERVER_CLOCK_PATH}?t=${asked}`, window.location.origin), {
    method: "HEAD",
    cache: "no-store",
    signal,
  });
  const server = Date.parse(response.headers.get("Date") ?? "");
  if (Number.isNaN(server)) throw new Error("The answer has no Date header.");
  const age = Number(response.headers.get("Age")) || 0;
  return server + age * 1_000 + DATE_HEADER_PRECISION_MS - asked;
}

export function useClockOffset(): number {
  const offset = useQuery({
    queryKey: serverClockKeys.offset,
    queryFn: ({ signal }) => fetchClockOffset(signal),
    staleTime: 0,
    retry: 2,
    refetchOnWindowFocus: "always",
    refetchInterval: REFRESH_MS,
  });
  return offset.data ?? 0;
}
