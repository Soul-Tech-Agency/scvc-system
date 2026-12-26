import { useLayoutEffect, useRef, type RefObject } from "react";

import { glide, type Move } from "./motion";

export function useGlide(grid: RefObject<HTMLElement | null>, cells: string): void {
  const before = useRef({ width: 0, cells, places: new Map<string, readonly [number, number]>() });
  useLayoutEffect(() => {
    if (!grid.current) return;
    const { width, places, ...last } = before.current;
    const moved: Move[] = [];
    const seenFrom = -grid.current.getBoundingClientRect().top;
    const seenTo = seenFrom + window.innerHeight;
    const now = { width: grid.current.offsetWidth, cells, places: new Map<string, readonly [number, number]>() };
    for (const item of grid.current.querySelectorAll<HTMLElement>(":scope > section[data-card-id], :scope > [data-landing]")) {
      const key = item.dataset.cardId ?? "";
      const [x, y] = [item.offsetLeft, item.offsetTop];
      const [left, top] = places.get(key) ?? [x, y];
      const isSeen = Math.min(y, top) < seenTo && Math.max(y, top) + item.offsetHeight > seenFrom;
      const hasMoved = item.dataset.dragged === undefined && (left !== x || top !== y);
      if (last.cells !== cells && width === now.width && hasMoved && isSeen) moved.push([item, left - x, top - y]);
      now.places.set(key, [x, y]);
    }
    before.current = now;
    glide(moved);
  });
}
