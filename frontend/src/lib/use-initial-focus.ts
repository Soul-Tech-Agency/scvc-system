import { useEffect, useRef } from "react";

const PERSON_EVENTS = ["pointerdown", "keydown", "input"] as const;

export function useInitialFocus(ready: boolean, focus: () => void): void {
  const settled = useRef(false);

  useEffect(() => {
    const settle = () => {
      settled.current = true;
    };
    for (const type of PERSON_EVENTS) document.addEventListener(type, settle, true);
    return () => {
      for (const type of PERSON_EVENTS) document.removeEventListener(type, settle, true);
    };
  }, []);

  useEffect(() => {
    if (!ready || settled.current) return;
    settled.current = true;
    focus();
  });
}
