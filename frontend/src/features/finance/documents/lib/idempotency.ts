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
