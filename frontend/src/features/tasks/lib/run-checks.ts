import { useState } from "react";
import { z } from "zod";

import { useActiveCompany, type ActiveCompany } from "@/lib/account/active-company-context";
import { draftKey, readDraft, removeDraft, writeDraft } from "@/lib/drafts";

import type { RoutineRun } from "../api/routine-runs";

const VERSION = 1;
const STEP = "itens";
const keptSchema = z.object({ checked: z.array(z.string()) });

function checksKey(active: ActiveCompany | null, runId: string): string | null {
  return active?.userId ? draftKey(active.userId, active.company.id, `execucao:${runId}`) : null;
}

export function forgetRunChecks(active: ActiveCompany | null, runId: string): void {
  const key = checksKey(active, runId);
  if (key) removeDraft(key);
}

function keptChecks(key: string | null): string[] {
  const kept = key ? keptSchema.safeParse(readDraft(key, VERSION)?.values) : null;
  return kept?.data?.checked ?? [];
}

export function useRunChecks(runId: string) {
  const key = checksKey(useActiveCompany(), runId);
  const [checked, setChecked] = useState(() => keptChecks(key));
  const change = (ids: string[]) => {
    setChecked(ids);
    if (!key) return;
    if (ids.length === 0) removeDraft(key);
    else
      writeDraft(key, {
        version: VERSION,
        savedAt: new Date().toISOString(),
        step: STEP,
        furthest: STEP,
        values: { checked: ids },
        omitted: [],
      });
  };
  return { checked, change };
}

export function unrecordedItems(run: Pick<RoutineRun, "status" | "items">, checked: readonly string[]): RoutineRun["items"] {
  return run.status === "done" ? run.items.filter((item) => !item.checked && checked.includes(item.item_id)) : [];
}
