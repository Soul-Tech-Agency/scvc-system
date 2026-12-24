import {
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  type FocusEventHandler,
  type MouseEventHandler,
  type Ref,
} from "react";

type PrefillOptions = {
  ref?: Ref<HTMLInputElement>;
  value: unknown;
  replaceable: boolean;
  onFocus?: FocusEventHandler<HTMLInputElement>;
  onMouseUp?: MouseEventHandler<HTMLInputElement>;
  onClick?: MouseEventHandler<HTMLInputElement>;
};

function selectAll(input: HTMLInputElement) {
  input.setSelectionRange(0, input.value.length);
}

export function useReplaceablePrefill({ ref, value, replaceable, onFocus, onMouseUp, onClick }: PrefillOptions) {
  const input = useRef<HTMLInputElement>(null);
  const awaitingClick = useRef(false);
  useImperativeHandle(ref, () => input.current as HTMLInputElement);

  useLayoutEffect(() => {
    if (!replaceable || !input.current || document.activeElement !== input.current) return;
    awaitingClick.current = true;
    selectAll(input.current);
  }, [replaceable, value]);

  const handleFocus: FocusEventHandler<HTMLInputElement> = (event) => {
    if (replaceable) {
      awaitingClick.current = true;
      selectAll(event.currentTarget);
    }
    onFocus?.(event);
  };

  const handleMouseUp: MouseEventHandler<HTMLInputElement> = (event) => {
    if (replaceable && awaitingClick.current) event.preventDefault();
    onMouseUp?.(event);
  };

  const handleClick: MouseEventHandler<HTMLInputElement> = (event) => {
    const field = event.currentTarget;
    if (replaceable && awaitingClick.current && field.selectionStart === field.selectionEnd) selectAll(field);
    awaitingClick.current = false;
    onClick?.(event);
  };

  return { ref: input, onFocus: handleFocus, onMouseUp: handleMouseUp, onClick: handleClick };
}
