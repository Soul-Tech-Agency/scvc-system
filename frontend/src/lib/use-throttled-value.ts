import { useEffect, useRef, useState } from "react";

export function useThrottledValue<T>(value: T, interval: number): T {
  const [throttled, setThrottled] = useState(value);
  const last = useRef(0);

  useEffect(() => {
    if (Object.is(value, throttled)) return;
    const wait = Math.max(0, last.current + interval - Date.now());
    const timer = setTimeout(() => {
      last.current = Date.now();
      setThrottled(value);
    }, wait);
    return () => clearTimeout(timer);
  }, [value, throttled, interval]);

  return throttled;
}
