import { type DecimalFieldValue, isInvalidNumber } from "@/lib/form-schemas";
import { GRAMS_PER_KG, formatQuantity, kgDecimalToGrams } from "@/lib/units";

import type { SplitCandidate } from "../api/types";

export const MAX_SPLIT_LINES = 20;

export type LineQuantity = { contractId: string | null; grams: number };

export type LineRoom = { room: number | null; excess: number; completes: boolean };

export type ExcessTarget = { contractId: string; number: string | null };

export type SummaryState = "exact" | "under" | "over";

export function gramsToKgText(grams: number | null | undefined): string | null {
  if (grams == null || grams <= 0) return null;
  const whole = Math.trunc(grams / GRAMS_PER_KG);
  const fraction = String(grams % GRAMS_PER_KG).padStart(3, "0").replace(/0+$/, "");
  return fraction ? `${whole}.${fraction}` : String(whole);
}

export function gramsOfValue(value: DecimalFieldValue | undefined): number {
  if (value == null || isInvalidNumber(value)) return 0;
  return kgDecimalToGrams(value) ?? 0;
}

export function kgText(grams: number): string {
  return formatQuantity(grams, "kg");
}

export function scText(grams: number): string {
  return formatQuantity(grams, "sc");
}

export function kgScText(grams: number): string {
  return `${kgText(grams)} (${scText(grams)})`;
}

export function sumGrams(lines: readonly LineQuantity[]): number {
  return lines.reduce((sum, line) => sum + line.grams, 0);
}

export function summaryState(ticketGrams: number, allocated: number): SummaryState {
  if (allocated > ticketGrams) return "over";
  return allocated === ticketGrams ? "exact" : "under";
}

function candidateOf(candidates: readonly SplitCandidate[], contractId: string | null): SplitCandidate | null {
  if (!contractId) return null;
  return candidates.find((candidate) => candidate.contract_id === contractId) ?? null;
}

export function lineRooms(lines: readonly LineQuantity[], candidates: readonly SplitCandidate[]): LineRoom[] {
  const used = new Map<string, number>();
  return lines.map((line) => {
    const candidate = candidateOf(candidates, line.contractId);
    if (!candidate || !line.contractId) return { room: null, excess: 0, completes: false };
    const before = used.get(line.contractId) ?? 0;
    used.set(line.contractId, before + line.grams);
    const room = Math.max(candidate.remaining - before, 0);
    const excess = Math.max(line.grams - room, 0);
    const completes = !candidate.complete && room > 0 && line.grams === room;
    return { room, excess, completes };
  });
}

function roomLeft(lines: readonly LineQuantity[], candidate: SplitCandidate): number {
  const taken = lines
    .filter((line) => line.contractId === candidate.contract_id)
    .reduce((sum, line) => sum + line.grams, 0);
  return Math.max(candidate.remaining - taken, 0);
}

export function excessTarget(
  lines: readonly LineQuantity[],
  index: number,
  candidates: readonly SplitCandidate[],
): ExcessTarget | null {
  const contractId = lines[index]?.contractId;
  const start = candidates.findIndex((candidate) => candidate.contract_id === contractId);
  if (start < 0) return null;
  const next = candidates
    .slice(start + 1)
    .find((candidate) => !candidate.complete && roomLeft(lines, candidate) > 0);
  return next ? { contractId: next.contract_id, number: next.number } : null;
}

export type ExcessMove = { lines: LineQuantity[]; targetIndex: number; moved: number };

export function moveExcess(
  lines: readonly LineQuantity[],
  index: number,
  candidates: readonly SplitCandidate[],
): ExcessMove | null {
  const target = excessTarget(lines, index, candidates);
  const excess = lineRooms(lines, candidates)[index]?.excess ?? 0;
  if (!target || excess <= 0) return null;
  const next = lines.map((line, position) =>
    position === index ? { ...line, grams: line.grams - excess } : { ...line },
  );
  const existing = next.findIndex((line) => line.contractId === target.contractId);
  if (existing >= 0) {
    next[existing] = { ...next[existing], grams: next[existing].grams + excess };
    return { lines: next, targetIndex: existing, moved: excess };
  }
  next.splice(index + 1, 0, { contractId: target.contractId, grams: excess });
  return { lines: next, targetIndex: index + 1, moved: excess };
}

export function fillRest(
  lines: readonly LineQuantity[],
  candidates: readonly SplitCandidate[],
  ticketGrams: number,
): LineQuantity[] {
  let left = ticketGrams - sumGrams(lines);
  const chosen = new Set(lines.map((line) => line.contractId).filter(Boolean));
  const added: LineQuantity[] = [];
  for (const candidate of candidates) {
    if (left <= 0) break;
    if (candidate.complete || chosen.has(candidate.contract_id) || candidate.remaining <= 0) continue;
    const take = Math.min(candidate.remaining, left);
    added.push({ contractId: candidate.contract_id, grams: take });
    left -= take;
  }
  return [...lines, ...added];
}

export function contractLineQuantity(
  lines: readonly LineQuantity[],
  candidate: SplitCandidate | null,
  ticketGrams: number,
): number {
  const unallocated = Math.max(ticketGrams - sumGrams(lines), 0);
  if (!candidate) return unallocated;
  return Math.min(unallocated, roomLeft(lines, candidate));
}
