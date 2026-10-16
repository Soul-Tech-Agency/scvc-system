import { useEffect, useRef, type RefObject } from "react";

const INVALID = '[aria-invalid="true"], [data-invalid="true"]';

export function useFocusOnSubmit(
  element: RefObject<HTMLElement | null>,
  invalid: boolean,
  submitCount: number,
): void {
  const handled = useRef(submitCount);
  useEffect(() => {
    if (submitCount === handled.current) return;
    handled.current = submitCount;
    const target = element.current;
    if (!target || !invalid) return;
    const first = target.closest("form")?.querySelector(INVALID);
    if (first === target) target.focus();
  }, [element, invalid, submitCount]);
}
