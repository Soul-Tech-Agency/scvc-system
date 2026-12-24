import { useEffect, useRef } from "react";

export function useUploadComeback(waiting: boolean, onComeback: () => void): void {
  const latest = useRef(onComeback);
  useEffect(() => {
    latest.current = onComeback;
  });
  useEffect(() => {
    if (!waiting) return;
    const online = () => latest.current();
    const visible = () => {
      if (document.visibilityState === "visible") latest.current();
    };
    window.addEventListener("online", online);
    document.addEventListener("visibilitychange", visible);
    return () => {
      window.removeEventListener("online", online);
      document.removeEventListener("visibilitychange", visible);
    };
  }, [waiting]);
}

export function useScreenAwake(active: boolean): void {
  useEffect(() => {
    if (!active || !("wakeLock" in navigator)) return;
    let lock: WakeLockSentinel | null = null;
    let ended = false;
    const request = async () => {
      if (document.visibilityState !== "visible") return;
      try {
        const next = await navigator.wakeLock.request("screen");
        if (ended) await next.release();
        else lock = next;
      } catch {
        lock = null;
      }
    };
    const visible = () => void request();
    void request();
    document.addEventListener("visibilitychange", visible);
    return () => {
      ended = true;
      document.removeEventListener("visibilitychange", visible);
      void lock?.release().catch(() => undefined);
    };
  }, [active]);
}
