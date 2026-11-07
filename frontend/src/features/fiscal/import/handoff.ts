import { draftKey, readDraft, removeDraft, writeDraft } from "@/lib/drafts";

const VERSION = 1;

export type StoredDecision = { skip?: boolean };

const FRESH_MS = 15 * 60 * 1000;

function keyOf(userId: string, companyId: string, batchId: string): string {
  return draftKey(userId, companyId, `importar-${batchId}`);
}

export function saveHandoff(userId: string, companyId: string, batchId: string, decisions: Record<string, StoredDecision>): void {
  writeDraft(keyOf(userId, companyId, batchId), {
    version: VERSION,
    savedAt: new Date().toISOString(),
    step: "review",
    furthest: "review",
    values: decisions,
    omitted: [],
  });
}

export function eraseHandoff(userId: string, companyId: string, batchId: string): void {
  removeDraft(keyOf(userId, companyId, batchId));
}

export function peekHandoff(userId: string, companyId: string, batchId: string): Record<string, StoredDecision> | null {
  const key = keyOf(userId, companyId, batchId);
  const draft = readDraft(key, VERSION);
  if (!draft || typeof draft.values !== "object" || draft.values === null) return null;
  const savedAt = Date.parse(String(draft.savedAt));
  if (!Number.isFinite(savedAt) || Date.now() - savedAt > FRESH_MS) {
    removeDraft(key);
    return null;
  }
  const kept: Record<string, StoredDecision> = {};
  for (const [id, value] of Object.entries(draft.values as Record<string, StoredDecision>)) {
    if (value?.skip === true) kept[id] = { skip: true };
  }
  return kept;
}
