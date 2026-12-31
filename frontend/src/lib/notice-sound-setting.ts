import { useSyncExternalStore } from "react";

export const NOTICE_SOUND_KEY = "som_dos_avisos";
const OFF = "desligado";

const listeners = new Set<() => void>();
let chosen: boolean | null = null;

function stored(): boolean | null {
  try {
    return window.localStorage.getItem(NOTICE_SOUND_KEY) !== OFF;
  } catch {
    return null;
  }
}

export function isNoticeSoundOn(): boolean {
  return chosen ?? stored() ?? true;
}

export function setNoticeSoundOn(on: boolean): void {
  try {
    if (on) window.localStorage.removeItem(NOTICE_SOUND_KEY);
    else window.localStorage.setItem(NOTICE_SOUND_KEY, OFF);
    chosen = null;
  } catch {
    chosen = on;
  }
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  const onStorage = (event: StorageEvent) => {
    if (event.key === null || event.key === NOTICE_SOUND_KEY) listener();
  };
  listeners.add(listener);
  window.addEventListener("storage", onStorage);
  return () => {
    listeners.delete(listener);
    window.removeEventListener("storage", onStorage);
  };
}

export function useNoticeSoundOn(): boolean {
  return useSyncExternalStore(subscribe, isNoticeSoundOn, () => true);
}
