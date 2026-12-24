import { useRef, type FocusEventHandler, type FormEventHandler, type MouseEventHandler } from "react";

type InputHandlers = {
  onFocus?: FocusEventHandler<HTMLInputElement>;
  onInput?: FormEventHandler<HTMLInputElement>;
  onMouseUp?: MouseEventHandler<HTMLInputElement>;
  onClick?: MouseEventHandler<HTMLInputElement>;
};

function selectAll(input: HTMLInputElement) {
  input.setSelectionRange(0, input.value.length);
}

export function isZero(value: unknown): boolean {
  if (typeof value === "string") return value.trim() !== "" && Number(value) === 0;
  return value === 0;
}

export function useSelectZero(
  zero: boolean,
  { onFocus, onInput, onMouseUp, onClick }: InputHandlers,
): Required<InputHandlers> {
  const awaitingClick = useRef(false);

  return {
    onFocus: (event) => {
      awaitingClick.current = zero;
      if (zero) selectAll(event.currentTarget);
      onFocus?.(event);
    },
    onInput: (event) => {
      awaitingClick.current = false;
      onInput?.(event);
    },
    onMouseUp: (event) => {
      if (zero && awaitingClick.current) event.preventDefault();
      onMouseUp?.(event);
    },
    onClick: (event) => {
      if (zero && awaitingClick.current) selectAll(event.currentTarget);
      awaitingClick.current = false;
      onClick?.(event);
    },
  };
}

function insertion(input: HTMLInputElement, before: string): { text: string; start: number } | null {
  const end = input.selectionStart;
  const length = input.value.length - before.length;
  if (end === null || length <= 0 || end < length) return null;
  const start = end - length;
  if (input.value.slice(0, start) + input.value.slice(end) !== before) return null;
  return { text: input.value.slice(start, end), start };
}

export function digitsOverZero(input: HTMLInputElement, before: string): string {
  const inserted = insertion(input, before);
  return inserted && /\d/.test(inserted.text) ? inserted.text : input.value;
}

export function decimalOverZero(input: HTMLInputElement, before: string): string {
  const inserted = insertion(input, before);
  if (!inserted || !/\d/.test(inserted.text)) return input.value;
  const comma = before.indexOf(",");
  const beforeTheDecimals = comma < 0 ? inserted.start < before.length : inserted.start <= comma;
  return beforeTheDecimals ? inserted.text : input.value;
}
