import { useEffect, useLayoutEffect, useRef, useState, type MouseEvent, type PointerEvent } from "react";

import {
  cellAt,
  COLUMNS,
  sizeAt,
  type GridMeasures,
  type Place,
  type PlacedCard,
  type Position,
} from "../lib/grid/geometry";

const THRESHOLD = 4;
const TOP_EDGE = 104;
const BOTTOM_EDGE = 48;
const SCROLL_STEP = 12;

export type DragMode = "move" | "right" | "bottom" | "corner";
type Moving = { id: string; mode: DragMode };
type Drag = Moving & {
  pointerId: number;
  grid: HTMLElement;
  section: HTMLElement;
  start: Place;
  origin: Position;
  point: Position;
  grab: Position;
  started: boolean;
  sent: string;
};

function measure(grid: HTMLElement): GridMeasures | null {
  const { gridAutoRows, rowGap } = getComputedStyle(grid);
  const rowHeight = Number.parseFloat(gridAutoRows);
  return rowHeight > 0
    ? { width: grid.getBoundingClientRect().width, rowHeight, gap: Number.parseFloat(rowGap) || 0 }
    : null;
}

function spotOf({ grid, point, grab }: Drag): Position {
  const { left, top } = grid.getBoundingClientRect();
  return { x: point.x - left - grab.x, y: point.y - top - grab.y };
}

function placeAt(drag: Drag, measures: GridMeasures): Partial<Place> {
  const { mode, start } = drag;
  const spot = spotOf(drag);
  if (mode === "move") {
    const { x, y } = cellAt(spot, measures);
    return { x: Math.min(x, COLUMNS - start.w), y };
  }
  const { w, h } = sizeAt(spot, start, measures);
  return { ...(mode === "bottom" ? {} : { w }), ...(mode === "right" ? {} : { h }) };
}

function follow(drag: Drag, places: readonly PlacedCard[]): void {
  const measures = measure(drag.grid);
  const place = places.find(({ id }) => id === drag.id);
  if (drag.mode !== "move" || !measures || !place) return;
  const { x, y } = spotOf(drag);
  const { width, rowHeight, gap } = measures;
  drag.section.style.zIndex = "10";
  drag.section.style.translate = `${x - (place.x * (width + gap)) / COLUMNS}px ${y - place.y * (rowHeight + gap)}px`;
}

export function useDrag({
  places,
  disabled,
  onTake,
  onPlace,
  onDrop,
  onPutBack,
}: {
  places: readonly PlacedCard[];
  disabled: boolean;
  onTake: (id: string) => void;
  onPlace: (id: string, to: Partial<Place>) => void;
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
    drag.section.style.translate = "";
    drag.section.style.zIndex = "";
    setMoving(null);
    justDragged.current = true;
    setTimeout(() => (justDragged.current = false));
    return true;
  };

  const update = (drag: Drag) => {
    const measures = measure(drag.grid);
    if (!measures) return;
    const to = placeAt(drag, measures);
    const sent = JSON.stringify(to);
    if (sent !== drag.sent) {
      drag.sent = sent;
      latest.current.onPlace(drag.id, to);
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
      const isUp = point.y < TOP_EDGE && point.y < origin.y;
      const isDown =
        point.y > window.innerHeight - BOTTOM_EDGE &&
        point.y > origin.y &&
        drag.grid.getBoundingClientRect().bottom > window.innerHeight;
      if (isUp || isDown) window.scrollBy({ top: isUp ? -SCROLL_STEP : SCROLL_STEP, behavior: "instant" });
      frame = requestAnimationFrame(scroll);
    };
    const putBack = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      if (actions.current.release()) latest.current.onPutBack();
    };
    const followPage = () => {
      const drag = current.current;
      if (!drag) return;
      if (measure(drag.grid)) actions.current.update(drag);
      else if (actions.current.release()) latest.current.onPutBack();
    };
    frame = requestAnimationFrame(scroll);
    window.addEventListener("keydown", putBack, true);
    window.addEventListener("scroll", followPage);
    window.addEventListener("resize", followPage);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("keydown", putBack, true);
      window.removeEventListener("scroll", followPage);
      window.removeEventListener("resize", followPage);
    };
  }, [moving]);

  const lose = (event: PointerEvent) => {
    if (event.pointerId === current.current?.pointerId && release()) onPutBack();
  };

  const onPointerDown = (event: PointerEvent<HTMLElement>) => {
    const { currentTarget: grid, target, pointerId, clientX: x, clientY: y } = event;
    if (current.current || disabled || !event.isPrimary || event.button !== 0) return;
    if (!(target instanceof Element) || !grid.contains(target)) return;
    const mode = (target.closest<HTMLElement>("[data-resize]")?.dataset.resize ?? "move") as DragMode;
    const isHandle = target.closest("[data-card-handle]") !== null;
    if (event.pointerType !== "mouse" && !isHandle && mode !== "corner") return;
    if (!isHandle && target.closest("a, button")) return;
    const id = target.closest<HTMLElement>("[data-card-id]")?.dataset.cardId;
    const section = [...grid.querySelectorAll<HTMLElement>("section[data-card-id]")].find(
      ({ dataset }) => dataset.cardId === id,
    );
    const start = places.find((place) => place.id === id);
    if (!id || !section || !start || !measure(grid)) return;
    const { left, top, right, bottom } = section.getBoundingClientRect();
    const grab = mode === "move" ? { x: x - left, y: y - top } : { x: x - right, y: y - bottom };
    const point = { x, y };
    current.current = { id, mode, pointerId, grid, section, start, origin: point, point, grab, started: false, sent: "" };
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
      if (Math.hypot(drag.point.x - drag.origin.x, drag.point.y - drag.origin.y) < THRESHOLD) return;
      drag.started = true;
      drag.grid.setPointerCapture(drag.pointerId);
      onTake(drag.id);
      setMoving({ id: drag.id, mode: drag.mode });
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
