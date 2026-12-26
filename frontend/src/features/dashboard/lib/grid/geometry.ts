import { isObject } from "../known-value";

export const COLUMNS = 12;
export const MAX_ROW = 999;

export type Position = { x: number; y: number };
export type Size = { w: number; h: number };
export type Place = Position & Size;
export type PlacedCard = Place & { id: string };
export type CardKind = "number" | "harvests" | "chart" | "unknown";
export type StoredCard = { id: string; kind: CardKind; width?: unknown; grid?: unknown };
export type Bounds = { min: Size; max: Size };
export type Direction = "left" | "right" | "up" | "down";
export type GridMeasures = { width: number; rowHeight: number; gap: number };

const BOUNDS: Record<CardKind, Bounds> = {
  number: { min: { w: 3, h: 2 }, max: { w: COLUMNS, h: 4 } },
  harvests: { min: { w: 4, h: 3 }, max: { w: COLUMNS, h: 6 } },
  chart: { min: { w: 4, h: 3 }, max: { w: COLUMNS, h: 8 } },
  unknown: { min: { w: 1, h: 1 }, max: { w: COLUMNS, h: MAX_ROW } },
};

const HYSTERESIS = 0.15;
const EDGE_SPEED = 24;

const RELEASE_1_COLUMNS = 4;
const RELEASE_1_ROWS = 2;

const STEPS: Record<Direction, Position> = {
  left: { x: -1, y: 0 },
  right: { x: 1, y: 0 },
  up: { x: 0, y: -1 },
  down: { x: 0, y: 1 },
};

export function boundsOf(kind: CardKind): Bounds {
  return BOUNDS[kind];
}

function clamp(value: number, min: number, max: number): number {
  return Number.isFinite(value) ? Math.min(max, Math.max(min, Math.round(value))) : min;
}

function isWithin(value: unknown, min: number, max: number): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= min && value <= max;
}

function overlaps(a: Place, b: Place): boolean {
  return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

function bottomOf(places: readonly Place[]): number {
  return places.reduce((bottom, place) => Math.max(bottom, place.y + place.h), 0);
}

function compareReading(a: Position, b: Position): number {
  return a.y - b.y || a.x - b.x;
}

export function readingOrder<T extends Position>(cards: readonly T[]): T[] {
  return [...cards].sort(compareReading);
}

function readPlace(grid: unknown): Place | null {
  if (!isObject(grid)) return null;
  const { x, y, w, h } = grid;
  if (!isWithin(w, 1, COLUMNS) || !isWithin(h, 1, MAX_ROW)) return null;
  if (!isWithin(x, 0, COLUMNS - w) || !isWithin(y, 0, MAX_ROW)) return null;
  return { x, y, w, h };
}

function release1Size({ kind, width }: StoredCard): Size {
  return {
    w: (isWithin(width, 1, 3) ? width : 1) * RELEASE_1_COLUMNS,
    h: Math.max(RELEASE_1_ROWS, BOUNDS[kind].min.h),
  };
}

function rowsFrom(top: number): (size: Size) => Place {
  let x = 0;
  let y = top;
  let bottom = top;
  return (size) => {
    if (x + size.w > COLUMNS) {
      x = 0;
      y = bottom;
    }
    const place = { x, y, ...size };
    x += size.w;
    bottom = Math.max(bottom, y + size.h);
    return place;
  };
}

function firstFree(cards: readonly Place[], { w, h }: Size): Place | null {
  for (let y = 0; y <= MAX_ROW; y += 1) {
    for (let x = 0; x + w <= COLUMNS; x += 1) {
      const place = { x, y, w, h };
      if (!cards.some((card) => overlaps(place, card))) return place;
    }
  }
  return null;
}

function keepInRows(cards: readonly PlacedCard[]): PlacedCard[] {
  const kept: PlacedCard[] = cards.filter((card) => card.y <= MAX_ROW);
  const moved = new Map<string, PlacedCard>();
  for (const card of readingOrder(cards.filter(({ y }) => y > MAX_ROW))) {
    const next = { ...card, ...firstFree(kept, card) };
    kept.push(next);
    moved.set(card.id, next);
  }
  return cards.map((card) => moved.get(card.id) ?? card);
}

export function placeCards(cards: readonly StoredCard[]): PlacedCard[] {
  const taken: Place[] = [];
  const stored = cards.map((card) => {
    const place = readPlace(card.grid);
    if (!place || taken.some((other) => overlaps(place, other))) return null;
    taken.push(place);
    return place;
  });
  const placeNext = rowsFrom(bottomOf(taken));
  const placed = cards.map((card, index) => ({ id: card.id, ...(stored[index] ?? placeNext(release1Size(card))) }));
  return cards.reduce<PlacedCard[]>((places, card) => resizeCard(places, card.id, card.kind, {}), keepInRows(placed));
}

export function arrange(start: readonly PlacedCard[], id: string, place: Place): PlacedCard[] {
  const w = clamp(place.w, 1, COLUMNS);
  const h = clamp(place.h, 1, MAX_ROW);
  const active = { id, x: clamp(place.x, 0, COLUMNS - w), y: clamp(place.y, 0, MAX_ROW), w, h };
  const settled = new Map([[id, active]]);
  for (const card of readingOrder(start)) {
    if (card.id === id) continue;
    const others = [...settled.values()];
    let next = card;
    let blocker = others.find((other) => overlaps(next, other));
    while (blocker) {
      next = { ...card, y: blocker.y + blocker.h };
      blocker = others.find((other) => overlaps(next, other));
    }
    settled.set(card.id, next);
  }
  const cards = start.map((card) => settled.get(card.id) ?? card);
  return keepInRows(start.some((card) => card.id === id) ? cards : [...cards, active]);
}

export function moveCard(start: readonly PlacedCard[], id: string, to: Partial<Position>): PlacedCard[] {
  const card = start.find((item) => item.id === id);
  return card ? arrange(start, id, { ...card, ...to }) : [...start];
}

export function resizeCard(
  start: readonly PlacedCard[],
  id: string,
  kind: CardKind,
  to: Partial<Size>,
): PlacedCard[] {
  const card = start.find((item) => item.id === id);
  if (!card) return [...start];
  const { min, max } = BOUNDS[kind];
  const size = { ...card, ...to };
  const w = clamp(size.w, min.w, Math.max(min.w, Math.min(max.w, COLUMNS - card.x)));
  return arrange(start, id, { ...card, w, h: clamp(size.h, min.h, max.h) });
}

export function moveStep(card: Position, direction: Direction): Position {
  return { x: card.x + STEPS[direction].x, y: card.y + STEPS[direction].y };
}

export function resizeStep(card: Size, direction: Direction): Size {
  return { w: card.w + STEPS[direction].x, h: card.h + STEPS[direction].y };
}

export function closeEmptyRows(cards: readonly PlacedCard[]): PlacedCard[] {
  let bottom = 0;
  let empty = 0;
  const rows = new Map<string, number>();
  for (const card of readingOrder(cards)) {
    empty += Math.max(0, card.y - bottom);
    bottom = Math.max(bottom, card.y + card.h);
    rows.set(card.id, card.y - empty);
  }
  return cards.map((card) => ({ ...card, y: rows.get(card.id) ?? card.y }));
}

export function freePlace(cards: readonly Place[], size: Size): Place {
  const w = clamp(size.w, 1, COLUMNS);
  const h = clamp(size.h, 1, MAX_ROW);
  const last = readingOrder(cards).at(-1);
  if (!last) return { x: 0, y: 0, w, h };
  const bottom = bottomOf(cards);
  for (let y = last.y; y < Math.min(bottom, MAX_ROW + 1); y += 1) {
    for (let x = y === last.y ? last.x + last.w : 0; x + w <= COLUMNS; x += 1) {
      const place = { x, y, w, h };
      if (!cards.some((card) => overlaps(place, card))) return place;
    }
  }
  const after = { x: 0, y: bottom, w, h };
  return bottom <= MAX_ROW ? after : (firstFree(cards, after) ?? after);
}

function steady(value: number, last: number | undefined): number {
  return last !== undefined && Math.abs(value - last) < 0.5 + HYSTERESIS ? last : value;
}

export function cellAt(point: Position, { width, rowHeight, gap }: GridMeasures, last?: Partial<Position>): Position {
  return {
    x: clamp(steady((point.x * COLUMNS) / (width + gap), last?.x), 0, COLUMNS - 1),
    y: clamp(steady(point.y / (rowHeight + gap), last?.y), 0, MAX_ROW),
  };
}

export function sizeAt(point: Position, card: Position, { width, rowHeight, gap }: GridMeasures, last?: Partial<Size>): Size {
  return {
    w: clamp(steady(((point.x + gap) * COLUMNS) / (width + gap) - card.x, last?.w), 1, COLUMNS - card.x),
    h: clamp(steady((point.y + gap) / (rowHeight + gap) - card.y, last?.h), 1, MAX_ROW),
  };
}

export function scrollStep(depth: number): number {
  return depth > 0 ? Math.min(EDGE_SPEED, 1 + Math.ceil(depth / 4)) : 0;
}

export function phoneOrder<T extends Position & { phone?: unknown }>(cards: readonly T[]): T[] {
  const rank = ({ phone }: T) => (isWithin(phone, 0, MAX_ROW) ? phone : MAX_ROW + 1);
  return [...cards].sort((a, b) => rank(a) - rank(b) || compareReading(a, b));
}
