"use client";

import { useCallback, useEffect, useRef, useState } from "react";

import type { ImportRowData } from "./api-types";
import { downloadFileContent, patchFileFields } from "./import-api";
import { findKeyInPdf } from "./pdf-key-reader";

export const KEY_SEARCH_CONCURRENCY = 2;

export type KeySearch = {
  searching: ReadonlySet<string>;
  foundKeys: ReadonlyMap<string, string>;
  downloadFailed: ReadonlySet<string>;
  waiting: boolean;
  remember: (rowId: string, file: Blob) => void;
};

function needsSearch(row: ImportRowData): boolean {
  return (
    row.media === "pdf" &&
    row.status === "analysed" &&
    row.result_code === "pdf_pending" &&
    !row.fields?.access_key &&
    !row.note?.access_key
  );
}

export function useKeySearch({
  batchId,
  rows,
  enabled,
  onPatched,
}: {
  batchId: string;
  rows: readonly ImportRowData[];
  enabled: boolean;
  onPatched: (row: ImportRowData) => void;
}): KeySearch {
  const files = useRef(new Map<string, Blob>());
  const started = useRef(new Set<string>());
  const running = useRef(0);
  const [searching, setSearching] = useState<ReadonlySet<string>>(new Set());
  const [foundKeys, setFoundKeys] = useState<ReadonlyMap<string, string>>(new Map());
  const [downloadFailed, setDownloadFailed] = useState<ReadonlySet<string>>(new Set());
  const [finished, setFinished] = useState<ReadonlySet<string>>(new Set());
  const [tick, setTick] = useState(0);
  const onPatchedRef = useRef(onPatched);

  useEffect(() => {
    onPatchedRef.current = onPatched;
  }, [onPatched]);

  useEffect(() => {
    const wake = () => setTick((value) => value + 1);
    document.addEventListener("visibilitychange", wake);
    return () => document.removeEventListener("visibilitychange", wake);
  }, []);

  const remember = useCallback((rowId: string, file: Blob) => {
    files.current.set(rowId, file);
  }, []);

  useEffect(() => {
    if (!enabled || document.visibilityState === "hidden") return;
    const pending = rows.filter((row) => needsSearch(row) && !started.current.has(row.id));
    for (const row of pending) {
      if (running.current >= KEY_SEARCH_CONCURRENCY) break;
      started.current.add(row.id);
      running.current += 1;
      setSearching((current) => new Set(current).add(row.id));
      void (async () => {
        let key: string | null = null;
        try {
          let blob = files.current.get(row.id) ?? null;
          if (!blob) {
            try {
              blob = await downloadFileContent(batchId, row.id);
            } catch {
              setDownloadFailed((current) => new Set(current).add(row.id));
            }
          }
          key = blob ? await findKeyInPdf(blob) : null;
          if (key) {
            setFoundKeys((current) => new Map(current).set(row.id, key as string));
            const updated = await patchFileFields(batchId, row.id, { access_key: key });
            onPatchedRef.current(updated);
          }
        } catch {
          key = null;
        } finally {
          running.current -= 1;
          setFinished((current) => new Set(current).add(row.id));
          setSearching((current) => {
            const next = new Set(current);
            next.delete(row.id);
            return next;
          });
          setTick((value) => value + 1);
        }
      })();
    }
  }, [rows, enabled, batchId, tick]);

  const waiting = rows.some((row) => needsSearch(row) && !finished.has(row.id));
  return { searching, foundKeys, downloadFailed, waiting, remember };
}
