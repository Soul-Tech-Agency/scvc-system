export type ImpliedMap = Readonly<Record<string, readonly string[]>>;

export function lockedCodes(implied: ImpliedMap, selected: readonly string[]): Map<string, string> {
  const locks = new Map<string, string>();
  for (const code of selected) {
    for (const target of implied[code] ?? []) {
      if (!locks.has(target)) locks.set(target, code);
    }
  }
  return locks;
}

export function shownAsChecked(code: string, selected: readonly string[], locks: ReadonlyMap<string, string>): boolean {
  return selected.includes(code) || locks.has(code);
}
