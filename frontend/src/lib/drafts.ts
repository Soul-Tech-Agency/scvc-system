import { hashKey } from "@tanstack/react-query";

export const DRAFT_PREFIX = "rascunho:";
export const DRAFT_TTL_MS = 8 * 60 * 60 * 1000;

export type StepDraft = {
  version: number;
  savedAt: string;
  step: string;
  furthest: string;
  values: unknown;
  omitted: string[];
};

type DraftValues = Record<string, unknown>;

export type DraftClearListener = (matches: (key: string) => boolean) => void;

const clearListeners = new Set<DraftClearListener>();

export function subscribeDraftClears(listener: DraftClearListener): () => void {
  clearListeners.add(listener);
  return () => {
    clearListeners.delete(listener);
  };
}

function storage(): Storage | null {
  if (typeof window === "undefined") return null;
  try {
    return window.sessionStorage;
  } catch {
    return null;
  }
}

function isRecord(value: unknown): value is DraftValues {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isStepDraft(value: unknown): value is StepDraft {
  return (
    isRecord(value) &&
    typeof value.version === "number" &&
    typeof value.savedAt === "string" &&
    typeof value.step === "string" &&
    typeof value.furthest === "string" &&
    isRecord(value.values) &&
    Array.isArray(value.omitted) &&
    value.omitted.every((name) => typeof name === "string")
  );
}

function isExpired(draft: StepDraft, now: number): boolean {
  const savedAt = Date.parse(draft.savedAt);
  return Number.isNaN(savedAt) || now - savedAt > DRAFT_TTL_MS || savedAt - now > DRAFT_TTL_MS;
}

function draftKeys(store: Storage): string[] {
  const keys: string[] = [];
  for (let index = 0; index < store.length; index += 1) {
    const key = store.key(index);
    if (key?.startsWith(DRAFT_PREFIX)) keys.push(key);
  }
  return keys;
}

function parse(raw: string | null): StepDraft | null {
  if (raw === null) return null;
  try {
    const value: unknown = JSON.parse(raw);
    return isStepDraft(value) ? value : null;
  } catch {
    return null;
  }
}

export function draftKey(userId: string, companyId: string, formId: string): string {
  return `${DRAFT_PREFIX}${userId}:${companyId}:${formId}`;
}

export function removeDraft(key: string): void {
  try {
    storage()?.removeItem(key);
  } catch {
    return;
  }
}

export function readDraft(key: string, version: number, now: number = Date.now()): StepDraft | null {
  try {
    const draft = parse(storage()?.getItem(key) ?? null);
    if (draft && draft.version === version && !isExpired(draft, now)) return draft;
    removeDraft(key);
    return null;
  } catch {
    return null;
  }
}

export function writeDraft(key: string, draft: StepDraft): void {
  try {
    storage()?.setItem(key, JSON.stringify(draft));
  } catch {
    return;
  }
}

function removeWhere(matches: (key: string) => boolean): void {
  try {
    const store = storage();
    if (store) {
      for (const key of draftKeys(store)) {
        if (matches(key)) store.removeItem(key);
      }
    }
  } catch {
    return;
  } finally {
    for (const listener of clearListeners) listener(matches);
  }
}

export function clearAllDrafts(): void {
  removeWhere(() => true);
}

export function clearCompanyDrafts(companyId: string): void {
  removeWhere((key) => key.slice(DRAFT_PREFIX.length).split(":")[1] === companyId);
}

export function purgeExpiredDrafts(now: number = Date.now()): void {
  try {
    const store = storage();
    if (!store) return;
    for (const key of draftKeys(store)) {
      const draft = parse(store.getItem(key));
      if (!draft || isExpired(draft, now)) store.removeItem(key);
    }
  } catch {
    return;
  }
}

function hasValue(value: unknown): boolean {
  if (value === null || value === undefined || value === "" || value === false) return false;
  if (Array.isArray(value)) return value.length > 0;
  return true;
}

function valueAt(values: unknown, path: string): unknown {
  let current: unknown = values;
  for (const key of path.split(".")) {
    if (!isRecord(current) && !Array.isArray(current)) return undefined;
    current = (current as DraftValues)[key];
  }
  return current;
}

function unsetPath(values: unknown, path: string): void {
  const keys = path.split(".");
  const last = keys.pop();
  if (last === undefined) return;
  const parent = keys.length === 0 ? values : valueAt(values, keys.join("."));
  if (isRecord(parent) || Array.isArray(parent)) delete (parent as DraftValues)[last];
}

function isInvalidNumber(value: unknown): boolean {
  return isRecord(value) && Object.keys(value).length === 1 && typeof value.invalid === "string";
}

export type DraftSnapshot = { values: DraftValues; omitted: string[] };

export function draftSnapshot(values: unknown, sensitive: readonly string[]): DraftSnapshot {
  const omitted = sensitive.filter((path) => hasValue(valueAt(values, path)));
  const copy: unknown = JSON.parse(
    JSON.stringify(values ?? {}, (_key, value: unknown) => {
      if (typeof Blob !== "undefined" && value instanceof Blob) return undefined;
      if (isInvalidNumber(value)) return null;
      return value;
    }),
  );
  const kept = isRecord(copy) ? copy : {};
  for (const path of sensitive) unsetPath(kept, path);
  return { values: kept, omitted };
}

export function mergeDraftValues<T>(base: T, saved: unknown): T {
  if (isRecord(base) && isRecord(saved)) {
    const result: DraftValues = { ...base };
    for (const [key, value] of Object.entries(saved)) {
      result[key] = key in base ? mergeDraftValues(base[key], value) : value;
    }
    return result as T;
  }
  return saved === undefined ? base : (saved as T);
}

export function sameEntryAs(
  defaults: unknown,
  sent: unknown,
  { sensitive, filledByForm }: { sensitive: readonly string[]; filledByForm: readonly string[] },
): (values: unknown, changedByHand?: ReadonlySet<string>) => boolean {
  const kept = draftSnapshot(sent, sensitive).values;
  const omitted = sensitive.map((path) => valueAt(sent, path));
  return (values, changedByHand) => {
    const ignored = filledByForm.filter((path) => !changedByHand?.has(path));
    const compared = (entry: unknown) =>
      hashKey([mergeDraftValues(defaults, draftSnapshot(entry, [...sensitive, ...ignored]).values)]);
    return (
      compared(values) === compared(kept) &&
      sensitive.every((path, index) => {
        const value = valueAt(values, path);
        return !hasValue(value) || value === omitted[index];
      })
    );
  };
}
