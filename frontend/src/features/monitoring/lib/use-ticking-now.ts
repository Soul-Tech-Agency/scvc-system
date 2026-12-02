import { useEffect, useState } from "react";

export const STATUS_TICK_MS = 30_000;

export function useTickingNow(intervalMs: number = STATUS_TICK_MS): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), intervalMs);
    return () => window.clearInterval(timer);
  }, [intervalMs]);
  return now;
}
