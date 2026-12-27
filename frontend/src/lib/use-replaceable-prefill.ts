import {
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  type FocusEventHandler,
  type MouseEventHandler,
  type Ref,
} from "react";

import { keepSelectedUntilClick, selectAll } from "./filled-input";

type PrefillOptions = {
  ref?: Ref<HTMLInputElement>;
  value: unknown;
  replaceable: boolean;
  onFocus?: FocusEventHandler<HTMLInputElement>;
  onMouseDown?: MouseEventHandler<HTMLInputElement>;
};

export function useReplaceablePrefill({ ref, value, replaceable, onFocus, onMouseDown }: PrefillOptions) {
  const input = useRef<HTMLInputElement>(null);
  const awaitingClick = useRef(false);
  useImperativeHandle(ref, () => input.current as HTMLInputElement);

  useLayoutEffect(() => {
    if (!replaceable) awaitingClick.current = false;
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

  const handleMouseDown: MouseEventHandler<HTMLInputElement> = (event) => {
    keepSelectedUntilClick(event.currentTarget, awaitingClick);
    onMouseDown?.(event);
  };

  return { ref: input, onFocus: handleFocus, onMouseDown: handleMouseDown };
}
