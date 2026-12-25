import type { FocusEvent } from "react";

import { isPointerPressed } from "@/lib/after-pointer-release";

const ACTION_BAR = "[data-slot='form-actions'], [data-slot='step-actions']";

export function showAboveBar({ currentTarget, target }: FocusEvent<HTMLElement>): void {
  const bar = currentTarget.querySelector(ACTION_BAR);
  if (!bar || bar.contains(target) || !currentTarget.contains(target) || isPointerPressed()) return;
  const control = target.getBoundingClientRect();
  const { top, bottom } = bar.getBoundingClientRect();
  if (control.bottom > top && control.top < bottom) target.scrollIntoView({ block: "nearest" });
}
