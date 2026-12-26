import { useLayoutEffect, useRef, type RefObject } from "react";

import { glide } from "./motion";

export function useGlide(grid: RefObject<HTMLElement | null>): void {
  const before = useRef({ width: 0, places: new Map<string, readonly [number, number]>() });
  useLayoutEffect(() => {
    if (!grid.current) return;
    const { width, places } = before.current;
    const now = { width: grid.current.offsetWidth, places: new Map<string, readonly [number, number]>() };
    for (const item of grid.current.querySelectorAll<HTMLElement>(":scope > section[data-card-id], :scope > [data-landing]")) {
      const key = item.dataset.cardId ?? "";
      const [x, y] = [item.offsetLeft, item.offsetTop];
      const [left, top] = places.get(key) ?? [x, y];
      if (width === now.width && item.dataset.dragged === undefined && (left !== x || top !== y)) {
        glide(item, `${left - x}px`, `${top - y}px`);
      }
      now.places.set(key, [x, y]);
    }
    before.current = now;
  });
}
