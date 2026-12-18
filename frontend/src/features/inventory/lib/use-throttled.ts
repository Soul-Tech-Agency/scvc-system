import { useEffect, useRef, useState } from "react";

export function useThrottled<T>(value: T, wait: number): T {
  const [shown, setShown] = useState(value);
  const last = useRef(Number.NEGATIVE_INFINITY);

  useEffect(() => {
    if (Object.is(value, shown)) return;
    const delay = Math.max(0, wait - (performance.now() - last.current));
    const timer = setTimeout(() => {
      last.current = performance.now();
      setShown(value);
    }, delay);
    return () => clearTimeout(timer);
  }, [value, shown, wait]);

  return shown;
}
