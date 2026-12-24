import { useCallback, useEffect, useRef } from "react";

export type FindTarget = () => HTMLElement | null | undefined;

export function focusElement(element: HTMLElement | null | undefined): boolean {
  if (!element) return false;
  element.focus();
  return document.activeElement === element;
}

export function useNextFocus(): (find: FindTarget) => void {
  const next = useRef<FindTarget | null>(null);

  useEffect(() => {
    if (next.current && focusElement(next.current())) next.current = null;
  });

  return useCallback((find: FindTarget) => {
    next.current = find;
  }, []);
}
