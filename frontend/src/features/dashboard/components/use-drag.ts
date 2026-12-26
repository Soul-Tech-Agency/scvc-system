import { useEffect, useLayoutEffect, useRef, useState, type MouseEvent, type PointerEvent } from "react";

import type { LayoutCard } from "../api/types";
import {
  cellAt,
  COLUMNS,
  scrollStep,
  sizeAt,
  type GridMeasures,
  type Place,
  type PlacedCard,
  type Position,
  type Size,
} from "../lib/grid/geometry";
import { fadeAway, settle } from "../lib/motion";

const THRESHOLD = 4;
const TOP_EDGE = 104;
const BOTTOM_EDGE = 48;
const NEW_CARD_GRAB = { x: 24, y: 24 };

export type DragMode = "move" | "right" | "bottom" | "corner";
type View = GridMeasures & { left: number; top: number };
type Moving = { id: string; mode: DragMode; card?: LayoutCard };
type Drag = Moving & {
  pointerId: number;
  area: HTMLElement;
  list: Element | null;
  grid: HTMLElement;
  start: Place;
  origin: Position;
  point: Position;
  grab: Position;
  started: boolean;
  sent: string;
  view: View;
  cell?: Partial<Place>;
};

function measure(grid: HTMLElement): View | null {
  const { gridAutoRows, rowGap } = getComputedStyle(grid);
  const rowHeight = Number.parseFloat(gridAutoRows);
  if (!(rowHeight > 0)) return null;
  const { left, top, width } = grid.getBoundingClientRect();
  return { left, top, width, rowHeight, gap: Number.parseFloat(rowGap) || 0 };
}

function sectionOf(grid: HTMLElement, id: string | undefined): HTMLElement | undefined {
  return [...grid.querySelectorAll<HTMLElement>("section[data-card-id]")].find(({ dataset }) => dataset.cardId === id);
}

function overlayOf(grid: HTMLElement, id: string): HTMLElement | null {
  return grid.querySelector<HTMLElement>(`div[data-card-id="${id}"]`);
}

function isStarting({ list, point, origin }: Drag): boolean {
  if (!list) return Math.hypot(point.x - origin.x, point.y - origin.y) >= THRESHOLD;
  const { left, right, top, bottom } = list.getBoundingClientRect();
  return point.x < left || point.x > right || point.y < top || point.y > bottom;
}

function isOver({ point, view }: Drag): boolean {
  const { left, top, width } = view;
  return point.x >= left && point.x <= left + width && point.y >= top;
}

function spotOf({ point, grab, view }: Drag): Position {
  return { x: point.x - view.left - grab.x, y: point.y - view.top - grab.y };
}

function placeAt(drag: Drag): Partial<Place> | null {
  const { mode, start, view } = drag;
  if (drag.card && !isOver(drag)) return null;
  const spot = spotOf(drag);
  if (mode === "move") {
    const { x, y } = cellAt(spot, view, drag.cell);
    return { x: Math.min(x, COLUMNS - start.w), y };
  }
  const { w, h } = sizeAt(spot, start, view, drag.cell);
  return { ...(mode === "bottom" ? {} : { w }), ...(mode === "right" ? {} : { h }) };
}

function follow(drag: Drag, places: readonly PlacedCard[]): void {
  const place = places.find(({ id }) => id === drag.id);
  if (!place) return;
  const { x, y } = spotOf(drag);
  const { width, rowHeight, gap } = drag.view;
  const [column, row] = [(width + gap) / COLUMNS, rowHeight + gap];
  const [left, top] = [place.x * column, place.y * row];
  if (drag.mode === "move") {
    const section = sectionOf(drag.grid, drag.id);
    if (!section) return;
    section.dataset.dragged = "";
    section.style.zIndex = "10";
    section.style.translate = `${x - left}px ${y - top}px`;
    return;
  }
  const box = overlayOf(drag.grid, drag.id);
  if (!box) return;
  box.dataset.dragged = "";
  const tall = drag.mode === "right" ? place.h * row - gap : y - top;
  const wide = drag.mode === "bottom" ? place.w * column - gap : x - left;
  box.style.width = `${Math.min(width - left, Math.max(column - gap, wide))}px`;
  box.style.height = `${Math.max(rowHeight, tall)}px`;
}

function letGo({ grid, id }: Drag): void {
  const section = sectionOf(grid, id);
  const box = overlayOf(grid, id);
  const mark = grid.querySelector<HTMLElement>("[data-landing]");
  if (mark) fadeAway(mark);
  if (box?.dataset.dragged !== undefined) {
    if (section) fadeAway(box, section);
    delete box.dataset.dragged;
    box.style.width = box.style.height = "";
  }
  if (!section) return;
  settle(section);
  delete section.dataset.dragged;
  section.style.translate = "";
  section.style.zIndex = "";
}

export function useDrag({
  places,
  disabled,
  newCard,
  onTake,
  onPlace,
  onDrop,
  onPutBack,
}: {
  places: readonly PlacedCard[];
  disabled: boolean;
  newCard: (itemId: string) => { card: LayoutCard; size: Size } | null;
  onTake: (id: string, card?: LayoutCard) => void;
  onPlace: (id: string, to: Partial<Place> | null, card?: LayoutCard) => void;
  onDrop: () => void;
  onPutBack: () => void;
}) {
  const [moving, setMoving] = useState<Moving | null>(null);
  const current = useRef<Drag | null>(null);
  const justDragged = useRef(false);
  const latest = useRef({ places, onPlace, onPutBack });

  useLayoutEffect(() => {
    latest.current = { places, onPlace, onPutBack };
    if (current.current?.started) follow(current.current, places);
  });

  const release = (): boolean => {
    const drag = current.current;
    current.current = null;
    if (!drag?.started) return false;
    letGo(drag);
    setMoving(null);
    justDragged.current = true;
    setTimeout(() => (justDragged.current = false));
    return true;
  };

  const update = (drag: Drag) => {
    const view = measure(drag.grid);
    if (!view) return;
    drag.view = view;
    const to = placeAt(drag);
    drag.cell = to ?? undefined;
    const sent = JSON.stringify(to);
    if (sent !== drag.sent) {
      drag.sent = sent;
      latest.current.onPlace(drag.id, to, drag.card);
    }
    follow(drag, latest.current.places);
  };

  const actions = useRef({ release, update });
  useLayoutEffect(() => {
    actions.current = { release, update };
  });

  useEffect(() => {
    if (!moving) return;
    let frame = 0;
    const scroll = () => {
      const drag = current.current;
      if (!drag) return;
      const { point, origin } = drag;
      const up = point.y < origin.y ? scrollStep(TOP_EDGE - point.y) : 0;
      const depth = point.y > origin.y ? point.y - (window.innerHeight - BOTTOM_EDGE) : 0;
      const down = depth > 0 && drag.grid.getBoundingClientRect().bottom > window.innerHeight ? scrollStep(depth) : 0;
      if (up || down) window.scrollBy({ top: down - up, behavior: "instant" });
      frame = requestAnimationFrame(scroll);
    };
    const putBack = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      if (actions.current.release()) latest.current.onPutBack();
    };
    const leave = () => {
      if (document.hidden && actions.current.release()) latest.current.onPutBack();
    };
    const followPage = () => {
      const drag = current.current;
      if (!drag) return;
      if (measure(drag.grid)) actions.current.update(drag);
      else if (actions.current.release()) latest.current.onPutBack();
    };
    frame = requestAnimationFrame(scroll);
    window.addEventListener("keydown", putBack, true);
    document.addEventListener("visibilitychange", leave);
    window.addEventListener("scroll", followPage);
    window.addEventListener("resize", followPage);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("keydown", putBack, true);
      document.removeEventListener("visibilitychange", leave);
      window.removeEventListener("scroll", followPage);
      window.removeEventListener("resize", followPage);
    };
  }, [moving]);

  const lose = (event: PointerEvent) => {
    if (event.pointerId === current.current?.pointerId && release()) onPutBack();
  };

  const onPointerDown = (event: PointerEvent<HTMLElement>) => {
    const { currentTarget: area, target, pointerId, clientX: x, clientY: y } = event;
    const grid = area.querySelector<HTMLElement>("[data-grid]");
    if (current.current || disabled || !event.isPrimary || event.button !== 0) return;
    if (!grid || !(target instanceof Element) || !area.contains(target)) return;
    const mode = (target.closest<HTMLElement>("[data-resize]")?.dataset.resize ?? "move") as DragMode;
    const isHandle = target.closest("[data-card-handle]") !== null;
    if (event.pointerType !== "mouse" && !isHandle && mode !== "corner") return;
    const point = { x, y };
    const itemId = target.closest<HTMLElement>("[data-gallery-item]")?.dataset.galleryItem;
    if (itemId !== undefined) {
      const view = measure(grid);
      const fresh = view && newCard(itemId);
      if (!fresh) return;
      const { card, size } = fresh;
      const start = { x: 0, y: 0, ...size };
      const list = target.closest("aside");
      const drag = { id: card.id, card, mode, pointerId, area, list, grid, start, origin: point, point, view };
      current.current = { ...drag, grab: NEW_CARD_GRAB, started: false, sent: "" };
      return;
    }
    if (!isHandle && target.closest("a, button")) return;
    const id = target.closest<HTMLElement>("[data-card-id]")?.dataset.cardId;
    const section = sectionOf(grid, id);
    const start = places.find((place) => place.id === id);
    const view = measure(grid);
    if (!id || !section || !start || !view) return;
    const { left, top, right, bottom } = section.getBoundingClientRect();
    const grab = mode === "move" ? { x: x - left, y: y - top } : { x: x - right, y: y - bottom };
    current.current = { id, mode, pointerId, area, list: null, grid, start, origin: point, point, grab, started: false, sent: "", cell: start, view };
  };

  const onPointerMove = (event: PointerEvent<HTMLElement>) => {
    const drag = current.current;
    if (!drag || event.pointerId !== drag.pointerId) return;
    if (event.buttons === 0) {
      lose(event);
      return;
    }
    drag.point = { x: event.clientX, y: event.clientY };
    if (!drag.started) {
      if (!isStarting(drag)) return;
      drag.started = true;
      drag.area.setPointerCapture(drag.pointerId);
      onTake(drag.id, drag.card);
      setMoving({ id: drag.id, mode: drag.mode, card: drag.card });
    }
    update(drag);
  };

  const onPointerUp = (event: PointerEvent<HTMLElement>) => {
    if (event.pointerId === current.current?.pointerId && release()) onDrop();
  };

  return {
    moving,
    dragProps: {
      onPointerDown,
      onPointerMove,
      onPointerUp,
      onPointerCancel: lose,
      onLostPointerCapture: (event: PointerEvent<HTMLElement>) => {
        if (event.target === event.currentTarget) lose(event);
      },
      onClickCapture: (event: MouseEvent) => {
        if (!justDragged.current) return;
        event.preventDefault();
        event.stopPropagation();
      },
    },
  };
}
