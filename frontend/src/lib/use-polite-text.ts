import { useEffect, useRef, useState } from "react";

export const POLITE_INTERVAL_MS = 1_000;

export function usePoliteText(text: string, intervalMs = POLITE_INTERVAL_MS): string {
  const [shown, setShown] = useState(text);
  const last = useRef(0);

  useEffect(() => {
    if (text === shown) return;
    const wait = Math.max(0, last.current + intervalMs - Date.now());
    const timer = setTimeout(() => {
      last.current = Date.now();
      setShown(text);
    }, wait);
    return () => clearTimeout(timer);
  }, [text, shown, intervalMs]);

  return shown;
}
