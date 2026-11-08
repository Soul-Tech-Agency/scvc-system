import { useCallback, useMemo, useRef } from "react";

export type KeyRing = { keyFor: (signature: string) => string; reset: () => void };

export function newKey(): string {
  return globalThis.crypto?.randomUUID?.() ?? `${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

export function createKeyRing(): KeyRing {
  let current: { signature: string; key: string } | null = null;
  return {
    keyFor(signature) {
      if (!current || current.signature !== signature) current = { signature, key: newKey() };
      return current.key;
    },
    reset() {
      current = null;
    },
  };
}

export function useKeyRing(): KeyRing {
  const current = useRef<{ signature: string; key: string } | null>(null);
  const keyFor = useCallback((signature: string) => {
    if (!current.current || current.current.signature !== signature) current.current = { signature, key: newKey() };
    return current.current.key;
  }, []);
  const reset = useCallback(() => {
    current.current = null;
  }, []);
  return useMemo(() => ({ keyFor, reset }), [keyFor, reset]);
}
