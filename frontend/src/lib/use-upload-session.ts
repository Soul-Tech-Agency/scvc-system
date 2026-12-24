import { useEffect, useRef } from "react";

export function useUploadComeback(waiting: boolean, onComeback: () => void, asking = false): void {
  const latest = useRef(onComeback);
  const missed = useRef(false);
  const justCalled = useRef(false);
  useEffect(() => {
    latest.current = onComeback;
  });
  useEffect(() => {
    if (!waiting) {
      missed.current = false;
      return;
    }
    const comeBack = () => {
      if (asking) {
        missed.current = true;
        return;
      }
      if (justCalled.current) return;
      justCalled.current = true;
      window.setTimeout(() => {
        justCalled.current = false;
      }, 0);
      latest.current();
    };
    if (!asking && missed.current) {
      missed.current = false;
      comeBack();
    }
    const online = () => comeBack();
    const visible = () => {
      if (document.visibilityState === "visible") comeBack();
    };
    window.addEventListener("online", online);
    document.addEventListener("visibilitychange", visible);
    return () => {
      window.removeEventListener("online", online);
      document.removeEventListener("visibilitychange", visible);
    };
  }, [waiting, asking]);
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
