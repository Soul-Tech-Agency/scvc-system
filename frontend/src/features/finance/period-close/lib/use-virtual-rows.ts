"use client";

import { defaultRangeExtractor, useWindowVirtualizer, type Range } from "@tanstack/react-virtual";
import { useCallback, useLayoutEffect, useRef, useState, type FocusEvent, type KeyboardEvent } from "react";

export const VIRTUALIZE_ABOVE = 200;

const ROW_ESTIMATE = 64;
const OVERSCAN = 12;
const FOCUSABLE = "button:not([disabled]), a[href], input:not([disabled]), [role='checkbox'], [tabindex]:not([tabindex='-1'])";

function focusablesOf(row: Element, selector = FOCUSABLE): HTMLElement[] {
  return [...row.querySelectorAll<HTMLElement>(selector)];
}

export type VirtualRow = { index: number; spaceBefore: number };

export type VirtualRows = {
  enabled: boolean;
  rows: readonly VirtualRow[];
  paddingBottom: number;
  attachBody: (node: HTMLTableSectionElement | null) => void;
  measureRow: (node: HTMLTableRowElement | null) => void;
  onBodyKeyDown: (event: KeyboardEvent<HTMLTableSectionElement>) => void;
  onBodyFocus: (event: FocusEvent<HTMLTableSectionElement>) => void;
  onBodyBlur: (event: FocusEvent<HTMLTableSectionElement>) => void;
  scrollToIndex: (index: number) => void;
  focusIndex: (index: number, selector?: string) => boolean;
};

function rowIndexOf(target: EventTarget | null): number | null {
  if (!(target instanceof Element)) return null;
  const row = target.closest<HTMLTableRowElement>("tr[data-index]");
  return row ? Number(row.dataset.index) : null;
}

export function useVirtualRows(keys: readonly string[]): VirtualRows {
  const count = keys.length;
  const enabled = count > VIRTUALIZE_ABOVE;
  const body = useRef<HTMLTableSectionElement | null>(null);
  const [scrollMargin, setScrollMargin] = useState(0);
  const [focusedKey, setFocusedKey] = useState<string | null>(null);

  useLayoutEffect(() => {
    if (!enabled) return;
    const measure = () => {
      if (body.current) setScrollMargin(Math.round(body.current.getBoundingClientRect().top + window.scrollY));
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(document.body);
    return () => observer.disconnect();
  }, [enabled]);

  const focusedIndex = focusedKey === null ? -1 : keys.indexOf(focusedKey);

  const getItemKey = useCallback((index: number) => keys[index] ?? index, [keys]);
  const rangeExtractor = useCallback(
    (range: Range) => {
      const indexes = defaultRangeExtractor(range);
      if (focusedIndex < 0 || indexes.includes(focusedIndex)) return indexes;
      return [...indexes, focusedIndex].sort((a, b) => a - b);
    },
    [focusedIndex],
  );

  const virtualizer = useWindowVirtualizer<HTMLTableRowElement, string | number>({
    count,
    enabled,
    estimateSize: () => ROW_ESTIMATE,
    overscan: OVERSCAN,
    scrollMargin,
    getItemKey,
    rangeExtractor,
    useFlushSync: false,
  });

  const items = enabled ? virtualizer.getVirtualItems() : [];
  const rows: VirtualRow[] = items.map((item, position) => {
    const previousEnd = position === 0 ? scrollMargin : (items[position - 1]?.end ?? scrollMargin);
    return { index: item.index, spaceBefore: Math.max(item.start - previousEnd, 0) };
  });
  const last = items[items.length - 1];
  const total = enabled ? virtualizer.getTotalSize() : 0;
  const paddingBottom = last ? Math.max(total - (last.end - scrollMargin), 0) : 0;

  const focusFrom = useCallback(
    (index: number, step: 1 | -1, selector?: string) => {
      const attempt = (left: number) => {
        const node = body.current;
        if (!node) return;
        for (let at = index; at >= 0 && at < count; at += step) {
          const row = node.querySelector(`tr[data-index='${at}']`);
          if (!row) break;
          const targets = focusablesOf(row, selector);
          const target = step === 1 ? targets[0] : targets[targets.length - 1];
          if (target) {
            target.focus();
            return;
          }
        }
        if (left > 0) window.requestAnimationFrame(() => attempt(left - 1));
      };
      attempt(10);
    },
    [count],
  );

  const onBodyKeyDown = useCallback(
    (event: KeyboardEvent<HTMLTableSectionElement>) => {
      if (!enabled || event.key !== "Tab" || event.altKey || event.ctrlKey || event.metaKey) return;
      if (!(event.target instanceof HTMLElement)) return;
      const row = event.target.closest<HTMLTableRowElement>("tr[data-index]");
      if (!row) return;
      const targets = focusablesOf(row);
      const step = event.shiftKey ? -1 : 1;
      const edge = step === 1 ? targets[targets.length - 1] : targets[0];
      if (edge !== event.target) return;
      const next = Number(row.dataset.index) + step;
      if (next < 0 || next >= count) return;
      if (body.current?.querySelector(`tr[data-index='${next}']`)) return;
      event.preventDefault();
      virtualizer.scrollToIndex(next, { align: "auto" });
      window.requestAnimationFrame(() => focusFrom(next, step));
    },
    [enabled, count, virtualizer, focusFrom],
  );

  const onBodyFocus = useCallback(
    (event: FocusEvent<HTMLTableSectionElement>) => {
      const index = rowIndexOf(event.target);
      setFocusedKey(index === null ? null : (keys[index] ?? null));
    },
    [keys],
  );

  const onBodyBlur = useCallback((event: FocusEvent<HTMLTableSectionElement>) => {
    if (event.relatedTarget instanceof Node && event.currentTarget.contains(event.relatedTarget)) return;
    setFocusedKey(null);
  }, []);

  const attachBody = useCallback((node: HTMLTableSectionElement | null) => {
    body.current = node;
  }, []);

  const scrollToIndex = useCallback(
    (index: number) => {
      if (enabled) {
        virtualizer.scrollToIndex(index, { align: "center" });
        return;
      }
      body.current?.querySelector(`tr[data-index='${index}']`)?.scrollIntoView({ block: "center" });
    },
    [enabled, virtualizer],
  );

  const focusIndex = useCallback(
    (index: number, selector?: string) => {
      if (index < 0 || index >= count) return false;
      if (enabled) virtualizer.scrollToIndex(index, { align: "auto" });
      focusFrom(index, 1, selector);
      return true;
    },
    [enabled, count, virtualizer, focusFrom],
  );

  return {
    enabled,
    rows,
    paddingBottom,
    attachBody,
    measureRow: virtualizer.measureElement,
    onBodyKeyDown,
    onBodyFocus,
    onBodyBlur,
    scrollToIndex,
    focusIndex,
  };
}
