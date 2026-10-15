import { useSyncExternalStore } from "react";

let requested = false;
const listeners = new Set<() => void>();

function emit(): void {
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function requestCompanyChoice(): void {
  if (requested) return;
  requested = true;
  emit();
}

export function settleCompanyChoice(): void {
  if (!requested) return;
  requested = false;
  emit();
}

export function isCompanyChoiceRequested(): boolean {
  return requested;
}

export function useCompanyChoiceRequested(): boolean {
  return useSyncExternalStore(subscribe, isCompanyChoiceRequested, () => false);
}
