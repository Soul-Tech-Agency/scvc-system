import { useSyncExternalStore } from "react";

function subscribe(onChange: () => void): () => void {
  window.addEventListener("popstate", onChange);
  return () => window.removeEventListener("popstate", onChange);
}

function currentSearch(): string {
  return window.location.search;
}

function serverSearch(): string {
  return "";
}

export function useSearchParam(name: string): string | null {
  const search = useSyncExternalStore(subscribe, currentSearch, serverSearch);
  return new URLSearchParams(search).get(name);
}
