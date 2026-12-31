import { useEffect, useEffectEvent, useRef } from "react";

import { spendPressesOutside } from "./spend-presses-outside";

export function useSpendPressesOutside(open: boolean, close: () => void) {
  const field = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const closePanel = useEffectEvent(close);
  useEffect(() => {
    if (!open) return;
    const isInside = (target: Element) =>
      Boolean(field.current?.contains(target) || panel.current?.contains(target));
    return spendPressesOutside(document, isInside, () => closePanel());
  }, [open]);
  return { field, panel };
}
