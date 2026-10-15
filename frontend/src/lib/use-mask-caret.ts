import {
  useCallback,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  type ChangeEvent,
  type Ref,
  type RefObject,
} from "react";

const SIGNIFICANT = /[0-9A-Za-z]/;

export function countSignificant(text: string): number {
  let count = 0;
  for (const character of text) {
    if (SIGNIFICANT.test(character)) count += 1;
  }
  return count;
}

export function caretAfter(masked: string, significant: number): number {
  if (significant <= 0) return 0;
  let count = 0;
  for (let index = 0; index < masked.length; index += 1) {
    if (SIGNIFICANT.test(masked[index])) count += 1;
    if (count === significant) return index + 1;
  }
  return masked.length;
}

export function useMaskCaret(input: RefObject<HTMLInputElement | null>) {
  const pending = useRef<number | null>(null);

  useLayoutEffect(() => {
    const element = input.current;
    const significant = pending.current;
    pending.current = null;
    if (!element || significant === null || element !== document.activeElement) return;
    const position = caretAfter(element.value, significant);
    element.setSelectionRange(position, position);
  });

  return useCallback((event: ChangeEvent<HTMLInputElement>) => {
    const { value, selectionStart } = event.target;
    pending.current =
      selectionStart === null || selectionStart >= value.length
        ? null
        : countSignificant(value.slice(0, selectionStart));
  }, []);
}

export function useForwardedInput(ref: Ref<HTMLInputElement> | undefined) {
  const input = useRef<HTMLInputElement>(null);
  useImperativeHandle(ref, () => input.current as HTMLInputElement, []);
  return input;
}
