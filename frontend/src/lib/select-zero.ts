import type { FocusEventHandler, MouseEventHandler } from "react";

type InputHandlers = {
  onFocus?: FocusEventHandler<HTMLInputElement>;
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

export function selectZeroHandlers(zero: boolean, { onFocus, onMouseUp, onClick }: InputHandlers): Required<InputHandlers> {
  return {
    onFocus: (event) => {
      if (zero) selectAll(event.currentTarget);
      onFocus?.(event);
    },
    onMouseUp: (event) => {
      if (zero) event.preventDefault();
      onMouseUp?.(event);
    },
    onClick: (event) => {
      if (zero) selectAll(event.currentTarget);
      onClick?.(event);
    },
  };
}
