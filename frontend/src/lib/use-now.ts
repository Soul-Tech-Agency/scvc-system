import { focusManager } from "@tanstack/react-query";
import { useSyncExternalStore } from "react";

import { todayInBrasilia } from "@/lib/period";

const TICK_MS = 60_000;

let now = 0;
let timer: number | null = null;
const listeners = new Set<() => void>();

function tick(): void {
  now = Date.now();
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  if (listeners.size === 0) {
    now = Date.now();
    timer = window.setInterval(tick, TICK_MS);
  }
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0 && timer !== null) {
      window.clearInterval(timer);
      timer = null;
    }
  };
}

function snapshot(): number {
  if (now === 0) now = Date.now();
  return now;
}

export function useNow(): number {
  return useSyncExternalStore(subscribe, snapshot, () => 0);
}

function subscribeToDay(listener: () => void): () => void {
  const stopClock = subscribe(listener);
  const stopFocus = focusManager.subscribe(listener);
  return () => {
    stopClock();
    stopFocus();
  };
}

export function useToday(): string {
  return useSyncExternalStore(subscribeToDay, todayInBrasilia, todayInBrasilia);
}
