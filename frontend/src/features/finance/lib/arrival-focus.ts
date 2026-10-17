let pendingPath: string | null = null;

export function focusHeadingOnArrival(path: string): void {
  pendingPath = path;
}

export function takeArrivalFocus(path: string): boolean {
  if (pendingPath !== path) return false;
  pendingPath = null;
  return true;
}
