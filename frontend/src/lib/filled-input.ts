import {
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  type FocusEventHandler,
  type FormEventHandler,
  type MouseEventHandler,
  type Ref,
  type RefObject,
} from "react";

type InputHandlers = {
  ref?: Ref<HTMLInputElement>;
  onFocus?: FocusEventHandler<HTMLInputElement>;
  onBlur?: FocusEventHandler<HTMLInputElement>;
  onInput?: FormEventHandler<HTMLInputElement>;
  onMouseDown?: MouseEventHandler<HTMLInputElement>;
};

export function selectAll(input: HTMLInputElement) {
  input.setSelectionRange(0, input.value.length);
}

export function keepSelectedUntilClick(input: HTMLInputElement, awaitingClick: RefObject<boolean>) {
  const holdCaret = (event: MouseEvent) => {
    if (awaitingClick.current) event.preventDefault();
  };
  const settle = () => {
    const collapsed = input.selectionStart === input.selectionEnd;
    if (awaitingClick.current && collapsed && document.activeElement === input) selectAll(input);
    awaitingClick.current = false;
  };
  window.addEventListener("mouseup", holdCaret, { capture: true, once: true });
  window.addEventListener("click", settle, { capture: true, once: true });
}

export function isZero(value: unknown): boolean {
  if (typeof value === "string") return value.trim() !== "" && Number(value) === 0;
  return value === 0;
}

export function useFilledInput(
  value: unknown,
  { ref, onFocus, onBlur, onInput, onMouseDown }: InputHandlers,
) {
  const input = useRef<HTMLInputElement>(null);
  const typing = useRef(false);
  const awaitingClick = useRef(false);
  const windowLeft = useRef(false);
  useImperativeHandle(ref, () => input.current as HTMLInputElement);

  const offer = (field: HTMLInputElement) => {
    awaitingClick.current = true;
    selectAll(field);
  };

  const markTyped = () => {
    typing.current = true;
    awaitingClick.current = false;
  };

  useLayoutEffect(() => {
    const field = input.current;
    if (field && !typing.current && document.activeElement === field) {
      awaitingClick.current = true;
      selectAll(field);
    }
  }, [value]);

  const handlers: Required<InputHandlers> = {
    ref: input,
    onFocus: (event) => {
      if (!windowLeft.current) typing.current = false;
      windowLeft.current = false;
      if (!typing.current) offer(event.currentTarget);
      onFocus?.(event);
    },
    onBlur: (event) => {
      windowLeft.current = document.activeElement === event.currentTarget;
      if (!windowLeft.current) {
        typing.current = false;
        awaitingClick.current = false;
      }
      onBlur?.(event);
    },
    onInput: (event) => {
      markTyped();
      onInput?.(event);
    },
    onMouseDown: (event) => {
      keepSelectedUntilClick(event.currentTarget, awaitingClick);
      onMouseDown?.(event);
    },
  };

  return { handlers, markTyped };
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
