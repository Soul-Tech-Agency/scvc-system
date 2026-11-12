import type { Partner } from "@/lib/records/partners";

export const DUPLICATE_PER_PAGE = 100;

export function normalizeName(name: string): string {
  return name
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase()
    .replace(/\s+/g, " ")
    .trim();
}

export function sameNamePartners(typed: string, candidates: readonly Partner[]): Partner[] {
  const wanted = normalizeName(typed);
  return candidates.filter((partner) => normalizeName(partner.name) === wanted);
}
