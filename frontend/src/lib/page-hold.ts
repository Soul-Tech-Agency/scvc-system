import { useEffect, useSyncExternalStore } from "react";

let holds = 0;
const listeners = new Set<() => void>();

function change(by: 1 | -1) {
  holds += by;
  listeners.forEach((listener) => listener());
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function HoldsPage() {
  useEffect(() => {
    change(1);
    return () => change(-1);
  }, []);
  return null;
}

export function usePageError(query: { data: unknown; error: unknown }): unknown {
  const held = useSyncExternalStore(
    subscribe,
    () => holds > 0,
    () => false,
  );
  return held && query.data !== undefined ? null : query.error;
}
