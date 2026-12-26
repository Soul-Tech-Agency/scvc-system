"use client";

import { useCallback, useEffect, useRef, useState } from "react";

import { isApiError } from "@/lib/api/api-error";

import { saveDraft } from "../../api/templates";
import type { DocumentDefinition, PathMessage, Template } from "../../api/types";
import { detailsOf } from "../preview/use-preview-query";

export const SAVE_DELAY_MS = 800;
export const RETRY_DELAYS_MS = [5_000, 15_000, 45_000];

export type SaveState =
  | { kind: "idle" }
  | { kind: "saving" }
  | { kind: "saved"; at: Date }
  | { kind: "failed"; invalid: boolean; forbidden?: boolean }
  | { kind: "conflict" };

export function useAutosave({
  templateId,
  rowVersion,
  stopWhenForbidden = false,
  onSaved,
  onInvalid,
}: {
  templateId: string;
  rowVersion: number;
  stopWhenForbidden?: boolean;
  onSaved: (template: Template) => void;
  onInvalid: (details: PathMessage[]) => void;
}) {
  const [state, setState] = useState<SaveState>({ kind: "idle" });
  const version = useRef(rowVersion);
  const pending = useRef<DocumentDefinition | null>(null);
  const running = useRef<Promise<boolean> | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const retry = useRef<ReturnType<typeof setTimeout> | null>(null);
  const attempts = useRef(0);
  const conflict = useRef(false);
  const callbacks = useRef({ onSaved, onInvalid });
  const runRef = useRef<() => Promise<boolean>>(() => Promise.resolve(true));

  useEffect(() => {
    callbacks.current = { onSaved, onInvalid };
  });

  const clearTimers = useCallback(() => {
    if (timer.current) clearTimeout(timer.current);
    if (retry.current) clearTimeout(retry.current);
    timer.current = null;
    retry.current = null;
  }, []);

  useEffect(() => clearTimers, [clearTimers]);

  const run = useCallback((): Promise<boolean> => {
    if (running.current) return running.current.then(() => (pending.current ? runRef.current() : true));
    const definition = pending.current;
    if (!definition || conflict.current) return Promise.resolve(!conflict.current);
    pending.current = null;
    setState({ kind: "saving" });
    const attempt = saveDraft(templateId, definition, version.current)
      .then((template) => {
        version.current = template.draft?.row_version ?? version.current + 1;
        attempts.current = 0;
        setState({ kind: "saved", at: new Date() });
        callbacks.current.onSaved(template);
        return true;
      })
      .catch((error: unknown) => {
        if (isApiError(error) && error.status === 409) {
          conflict.current = true;
          setState({ kind: "conflict" });
          return false;
        }
        if (isApiError(error) && error.status === 422) {
          setState({ kind: "failed", invalid: true });
          callbacks.current.onInvalid(detailsOf(error));
          return false;
        }
        pending.current = pending.current ?? definition;
        if (stopWhenForbidden && isApiError(error) && error.status === 403) {
          setState({ kind: "failed", invalid: false, forbidden: true });
          return false;
        }
        setState({ kind: "failed", invalid: false });
        const delay = RETRY_DELAYS_MS[attempts.current];
        attempts.current += 1;
        if (delay !== undefined) {
          retry.current = setTimeout(() => {
            retry.current = null;
            void runRef.current();
          }, delay);
        }
        return false;
      })
      .finally(() => {
        running.current = null;
      });
    running.current = attempt;
    return attempt;
  }, [stopWhenForbidden, templateId]);

  useEffect(() => {
    runRef.current = run;
  }, [run]);

  const schedule = useCallback(
    (definition: DocumentDefinition) => {
      pending.current = definition;
      if (timer.current) clearTimeout(timer.current);
      timer.current = setTimeout(() => {
        timer.current = null;
        void run();
      }, SAVE_DELAY_MS);
    },
    [run],
  );

  const flush = useCallback(
    (definition?: DocumentDefinition) => {
      if (definition) pending.current = definition;
      clearTimers();
      return run();
    },
    [clearTimers, run],
  );

  const reset = useCallback(
    (nextVersion: number) => {
      clearTimers();
      pending.current = null;
      conflict.current = false;
      attempts.current = 0;
      version.current = nextVersion;
      setState({ kind: "idle" });
    },
    [clearTimers],
  );

  return { state, schedule, flush, reset, rowVersion: () => version.current, isSaving: () => running.current !== null, hasPending: () => pending.current !== null || timer.current !== null };
}
