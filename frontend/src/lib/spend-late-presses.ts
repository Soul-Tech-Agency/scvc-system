import type { DOMAttributes, KeyboardEvent, MouseEvent, SyntheticEvent } from "react";

type PressHandlers = Pick<DOMAttributes<HTMLDivElement>, "onClickCapture" | "onKeyDownCapture">;

function spendIfClosed(event: SyntheticEvent<HTMLDivElement>) {
  if (event.currentTarget.dataset.state !== "closed") return;
  event.preventDefault();
  event.stopPropagation();
}

export function spendsLatePresses({ onClickCapture, onKeyDownCapture }: PressHandlers): PressHandlers {
  return {
    onClickCapture: (event: MouseEvent<HTMLDivElement>) => {
      onClickCapture?.(event);
      spendIfClosed(event);
    },
    onKeyDownCapture: (event: KeyboardEvent<HTMLDivElement>) => {
      onKeyDownCapture?.(event);
      if (event.key === "Enter" || event.key === " ") spendIfClosed(event);
    },
  };
}
