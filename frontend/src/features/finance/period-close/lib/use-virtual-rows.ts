"use client";

import { useWindowVirtualizer } from "@tanstack/react-virtual";
import { useCallback, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";

export const VIRTUALIZE_ABOVE = 200;

const ROW_ESTIMATE = 64;
const OVERSCAN = 12;
const FOCUSABLE = "button:not([disabled]), a[href], input:not([disabled]), [role='checkbox'], [tabindex]:not([tabindex='-1'])";

function focusablesOf(row: Element): HTMLElement[] {
  return [...row.querySelectorAll<HTMLElement>(FOCUSABLE)];
}

export type VirtualRow = { index: number; key: string | number | bigint };

export type VirtualRows = {
  enabled: boolean;
  rows: readonly VirtualRow[];
  paddingTop: number;
  paddingBottom: number;
  attachBody: (node: HTMLTableSectionElement | null) => void;
  measureRow: (node: HTMLTableRowElement | null) => void;
  onBodyKeyDown: (event: KeyboardEvent<HTMLTableSectionElement>) => void;
  scrollToIndex: (index: number) => void;
};

export function useVirtualRows(count: number): VirtualRows {
  const enabled = count > VIRTUALIZE_ABOVE;
  const body = useRef<HTMLTableSectionElement | null>(null);
  const [scrollMargin, setScrollMargin] = useState(0);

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

  const virtualizer = useWindowVirtualizer<HTMLTableRowElement>({
    count,
    enabled,
    estimateSize: () => ROW_ESTIMATE,
    overscan: OVERSCAN,
    scrollMargin,
  });

  const items = enabled ? virtualizer.getVirtualItems() : [];
  const first = items[0];
  const last = items[items.length - 1];
  const total = enabled ? virtualizer.getTotalSize() : 0;
  const paddingTop = first ? Math.max(first.start - scrollMargin, 0) : 0;
  const paddingBottom = last ? Math.max(total - (last.end - scrollMargin), 0) : 0;

  const focusFrom = useCallback(
    (index: number, step: 1 | -1) => {
      const attempt = (left: number) => {
        const node = body.current;
        if (!node) return;
        for (let at = index; at >= 0 && at < count; at += step) {
          const row = node.querySelector(`tr[data-index='${at}']`);
          if (!row) break;
          const targets = focusablesOf(row);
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

  return {
    enabled,
    rows: items.map((item) => ({ index: item.index, key: item.key })),
    paddingTop,
    paddingBottom,
    attachBody,
    measureRow: virtualizer.measureElement,
    onBodyKeyDown,
    scrollToIndex,
  };
}
