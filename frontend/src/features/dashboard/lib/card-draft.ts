import { draftKey, draftSnapshot, readDraft, removeDraft, writeDraft } from "@/lib/drafts";

import type { CardForm } from "./form-values";

const VERSION = 1;
const STEP = "card";

export type CardDraft = {
  read: () => CardForm | null;
  write: (form: CardForm) => void;
  remove: () => void;
};

export function cardDraft(
  userId: string | undefined,
  companyId: string | undefined,
  cardId: string | null,
): CardDraft {
  if (!userId || !companyId) return { read: () => null, write: () => undefined, remove: () => undefined };
  const key = draftKey(userId, companyId, `dashboard-card-${cardId ?? "new"}`);
  return {
    read() {
      const values = readDraft(key, VERSION)?.values as CardForm | undefined;
      return values && Array.isArray(values.rows) && values.rows.length > 0 ? values : null;
    },
    write(form) {
      writeDraft(key, {
        version: VERSION,
        savedAt: new Date().toISOString(),
        step: STEP,
        furthest: STEP,
        ...draftSnapshot(form, []),
      });
    },
    remove: () => removeDraft(key),
  };
}
