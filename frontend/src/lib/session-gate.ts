const listeners = new Set<() => void>();

let closedOn: string | null = null;

function setClosedOn(pathname: string | null): void {
  if (closedOn === pathname) return;
  closedOn = pathname;
  for (const listener of listeners) listener();
}

export function subscribeSessionGate(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function closeSessionGate(pathname: string): boolean {
  if (closedOn !== null) return false;
  setClosedOn(pathname);
  return true;
}

export function openSessionGate(): void {
  setClosedOn(null);
}

export function isSessionGateClosed(): boolean {
  return closedOn !== null;
}

export function blocksRequestsFrom(pathname: string): boolean {
  return closedOn !== null && closedOn === pathname;
}
