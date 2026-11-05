/** The same rule as the server's `normalize_for_search` (ADR 0016, Decision 2): case, accents and extension ignored. */
export function normalizeForSearch(value: string): string {
  return value
    .replace(/[._-]/g, " ")
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s]/gu, "")
    .replace(/\s+/g, " ")
    .trim();
}

export function nameWithoutExtension(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(0, dot) : name;
}

export function matchesName(query: string, names: readonly (string | null)[]): boolean {
  const wanted = normalizeForSearch(nameWithoutExtension(query));
  if (wanted === "") return true;
  return names.some((name) => name !== null && normalizeForSearch(nameWithoutExtension(name)).includes(wanted));
}
