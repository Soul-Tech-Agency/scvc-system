let closedOn: string | null = null;

export function closeSessionGate(pathname: string): boolean {
  if (closedOn !== null) return false;
  closedOn = pathname;
  return true;
}

export function openSessionGate(): void {
  closedOn = null;
}

export function isSessionGateClosed(): boolean {
  return closedOn !== null;
}

export function blocksRequestsFrom(pathname: string): boolean {
  return closedOn !== null && closedOn === pathname;
}
