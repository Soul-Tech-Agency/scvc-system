import { draftKey, readDraft, removeDraft, writeDraft } from "@/lib/drafts";

const VERSION = 1;

export type StoredDecision = { sig: string; skip?: boolean; restore?: boolean; upgrade?: boolean; keepSignature?: boolean };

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
  const draft = readDraft(keyOf(userId, companyId, batchId), VERSION);
  if (!draft || typeof draft.values !== "object" || draft.values === null) return null;
  return draft.values as Record<string, StoredDecision>;
}
