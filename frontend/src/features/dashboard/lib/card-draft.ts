import { draftKey, draftSnapshot, readDraft, removeDraft, writeDraft } from "@/lib/drafts";

import type { ChartId } from "../api/types";
import type { ChartForm } from "./chart-form-values";
import type { CardForm } from "./form-values";

const VERSION = 1;
const STEP = "card";

export type Draft<TForm> = {
  read: () => TForm | null;
  write: (form: TForm) => void;
  remove: () => void;
};
export type CardDraft = Draft<CardForm>;
export type ChartDraft = Draft<ChartForm>;

function formDraft<TForm extends Record<string, unknown>>(
  userId: string | undefined,
  companyId: string | undefined,
  name: string,
  isUsable: (values: TForm) => boolean,
): Draft<TForm> {
  if (!userId || !companyId) return { read: () => null, write: () => undefined, remove: () => undefined };
  const key = draftKey(userId, companyId, name);
  return {
    read() {
      const values = readDraft(key, VERSION)?.values as TForm | undefined;
      return values && isUsable(values) ? values : null;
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

export function cardDraft(
  userId: string | undefined,
  companyId: string | undefined,
  cardId: string | null,
): CardDraft {
  return formDraft<CardForm>(
    userId,
    companyId,
    `dashboard-card-${cardId ?? "new"}`,
    ({ rows }) => Array.isArray(rows) && rows.length > 0,
  );
}

export function chartDraft(
  userId: string | undefined,
  companyId: string | undefined,
  cardId: string | null,
  chart: ChartId,
): ChartDraft {
  return formDraft<ChartForm>(
    userId,
    companyId,
    `dashboard-chart-${cardId ?? `new-${chart}`}`,
    (values) => typeof values.title === "string" && typeof values.months === "string",
  );
}
