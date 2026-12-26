import { describe, expect, it } from "vitest";

import {
  arrange,
  boundsOf,
  cellAt,
  closeEmptyRows,
  COLUMNS,
  freePlace,
  MAX_ROW,
  moveCard,
  moveStep,
  phoneOrder,
  placeCards,
  readingOrder,
  resizeCard,
  resizeStep,
  scrollStep,
  sizeAt,
  type CardKind,
  type Direction,
  type Place,
  type PlacedCard,
  type StoredCard,
} from "./geometry";

const at = (id: string, x: number, y: number, w: number, h: number): PlacedCard => ({ id, x, y, w, h });
const grid = (x: number, y: number, w: number, h: number): Place => ({ x, y, w, h });
const old = (id: string, width: unknown, kind: CardKind = "number"): StoredCard => ({ id, kind, width });
const stored = (id: string, place: unknown, kind: CardKind = "number", width = 1): StoredCard => ({
  id,
  kind,
  width,
  grid: place,
});
const cardOf = (cards: readonly PlacedCard[], id: string) => cards.find((card) => card.id === id)!;

describe("placeCards", () => {
  it("places the example of AC-70", () => {
    const cards = [old("a", 1), old("b", 1), old("c", 2), old("d", 3), old("e", 1)];
    expect(placeCards(cards)).toEqual([
      at("a", 0, 0, 4, 2),
      at("b", 4, 0, 4, 2),
      at("c", 0, 2, 8, 2),
      at("d", 0, 4, 12, 2),
      at("e", 0, 6, 4, 2),
    ]);
  });

  it("starts a row under the tallest card of the one before", () => {
    const cards = [old("a", 1), old("b", 1, "harvests"), old("c", 1), old("d", 1)];
    expect(placeCards(cards)).toEqual([
      at("a", 0, 0, 4, 2),
      at("b", 4, 0, 4, 3),
      at("c", 8, 0, 4, 2),
      at("d", 0, 3, 4, 2),
    ]);
  });

  it.each([undefined, null, 0, 4, 1.5, "2", Number.NaN])("reads the width %s as 1", (width) => {
    expect(placeCards([old("a", width, "unknown")])).toEqual([at("a", 0, 0, 4, 2)]);
  });

  it("keeps the stored places, with their empty spaces and rows", () => {
    const cards = [stored("a", grid(6, 5, 3, 2)), stored("b", grid(0, 0, 4, 4))];
    expect(placeCards(cards)).toEqual([at("a", 6, 5, 3, 2), at("b", 0, 0, 4, 4)]);
  });

  it("puts the cards without a place after the last row, in their order", () => {
    const cards = [old("a", 2), stored("b", grid(0, 1, 4, 3)), old("c", 1), old("d", 1)];
    expect(placeCards(cards)).toEqual([
      at("a", 0, 4, 8, 2),
      at("b", 0, 1, 4, 3),
      at("c", 8, 4, 4, 2),
      at("d", 0, 6, 4, 2),
    ]);
  });

  it("keeps the first of two overlapping places, in the order of the cards", () => {
    const cards = [stored("a", grid(4, 0, 4, 2)), stored("b", grid(0, 0, 5, 4), "number", 2), stored("c", grid(0, 0, 4, 2))];
    expect(placeCards(cards)).toEqual([at("a", 4, 0, 4, 2), at("b", 0, 2, 8, 2), at("c", 0, 0, 4, 2)]);
  });

  it.each<[string, unknown]>([
    ["null", null],
    ["a text", "0,0"],
    ["a list", [0, 0, 4, 2]],
    ["a missing field", { x: 0, y: 5, w: 4 }],
    ["a text in a field", { x: "0", y: 5, w: 4, h: 2 }],
    ["part of a cell", grid(0.5, 5, 4, 2)],
    ["a negative column", grid(-1, 5, 4, 2)],
    ["a negative row", grid(0, -1, 4, 2)],
    ["a column past 12", grid(9, 5, 4, 2)],
    ["a row past 999", grid(0, 1000, 4, 2)],
    ["no width", grid(0, 5, 0, 2)],
    ["no height", grid(0, 5, 4, 0)],
    ["not a number", grid(0, Number.NaN, 4, 2)],
    ["no end", grid(0, 5, 4, Number.POSITIVE_INFINITY)],
  ])("treats a place with %s as absent", (_, place) => {
    expect(placeCards([stored("a", place)])).toEqual([at("a", 0, 0, 4, 2)]);
  });

  it("brings a size to the limits of the kind, and the others make room", () => {
    const cards = [stored("a", grid(9, 0, 3, 2), "harvests"), stored("b", grid(6, 0, 3, 2)), stored("c", grid(0, 0, 4, 6))];
    expect(placeCards(cards)).toEqual([at("a", 8, 0, 4, 3), at("b", 6, 3, 3, 2), at("c", 0, 0, 4, 4)]);
  });

  it("keeps the size of a card that this version doesn't know", () => {
    expect(placeCards([stored("a", grid(11, 0, 1, 40), "unknown")])).toEqual([at("a", 11, 0, 1, 40)]);
  });

  it("answers an empty dashboard", () => {
    expect(placeCards([])).toEqual([]);
  });
});

describe("the last row", () => {
  it("sends a pushed card to the first free place from the top", () => {
    const start = [at("a", 0, 0, 4, 2), at("b", 4, 998, 4, 2), at("c", 0, 998, 4, 2)];
    expect(moveCard(start, "a", { x: 2, y: MAX_ROW })).toEqual([
      at("a", 2, MAX_ROW, 4, 2),
      at("b", 4, 0, 4, 2),
      at("c", 0, 0, 4, 2),
    ]);
  });

  it("does the same with a card without a place and with a new one", () => {
    expect(placeCards([stored("a", grid(0, 998, 12, 4)), old("b", 2), old("c", 2)])).toEqual([
      at("a", 0, 998, 12, 4),
      at("b", 0, 0, 8, 2),
      at("c", 0, 2, 8, 2),
    ]);
    expect(freePlace([at("a", 0, 998, 12, 4)], { w: 4, h: 2 })).toEqual(grid(0, 0, 4, 2));
  });
});

describe("boundsOf", () => {
  it.each<[CardKind, number[]]>([
    ["number", [3, 2, 12, 4]],
    ["harvests", [4, 3, 12, 6]],
    ["chart", [4, 3, 12, 8]],
    ["unknown", [1, 1, 12, 999]],
  ])("limits %s", (kind, [minW, minH, maxW, maxH]) => {
    expect(boundsOf(kind)).toEqual({ min: { w: minW, h: minH }, max: { w: maxW, h: maxH } });
  });
});

describe("moveCard", () => {
  const start = [at("a", 0, 0, 4, 2), at("b", 4, 0, 4, 2), at("c", 4, 2, 4, 2), at("d", 8, 0, 4, 2)];

  it("pushes down only as much as needed, with whatever the pushed card pushes", () => {
    expect(moveCard(start, "a", { x: 3, y: 0 })).toEqual([
      at("a", 3, 0, 4, 2),
      at("b", 4, 2, 4, 2),
      at("c", 4, 4, 4, 2),
      at("d", 8, 0, 4, 2),
    ]);
    expect(moveCard(start, "a", { x: 3, y: 1 })).toEqual([
      at("a", 3, 1, 4, 2),
      at("b", 4, 3, 4, 2),
      at("c", 4, 5, 4, 2),
      at("d", 8, 0, 4, 2),
    ]);
  });

  it("returns everybody when the card leaves or goes back in the same gesture", () => {
    expect(moveCard(start, "a", { x: 0, y: 10 })).toEqual([at("a", 0, 10, 4, 2), ...start.slice(1)]);
    expect(moveCard(start, "a", { x: 0, y: 0 })).toEqual(start);
  });

  it("stops at the edges", () => {
    expect(cardOf(moveCard(start, "a", { x: -3, y: -1 }), "a")).toEqual(at("a", 0, 0, 4, 2));
    expect(cardOf(moveCard(start, "a", { x: 11, y: 2000 }), "a")).toEqual(at("a", 8, MAX_ROW, 4, 2));
  });

  it("changes nothing for a card that isn't there", () => {
    expect(moveCard(start, "z", { x: 0, y: 0 })).toEqual(start);
  });
});

describe("resizeCard", () => {
  const start = [at("a", 0, 0, 4, 2), at("b", 4, 0, 4, 2), at("c", 0, 2, 4, 2)];

  it("makes room for the larger card, and gives it back", () => {
    const larger = resizeCard(start, "a", "number", { w: 6, h: 3 });
    expect(larger).toEqual([at("a", 0, 0, 6, 3), at("b", 4, 3, 4, 2), at("c", 0, 3, 4, 2)]);
    expect(resizeCard(start, "a", "number", { w: 4, h: 2 })).toEqual(start);
  });

  it.each<[CardKind, number, number]>([
    ["number", 3, 2],
    ["harvests", 4, 3],
    ["chart", 4, 3],
    ["unknown", 1, 1],
  ])("stops %s at its smallest", (kind, w, h) => {
    expect(cardOf(resizeCard(start, "a", kind, { w: 0, h: 0 }), "a")).toEqual(at("a", 0, 0, w, h));
  });

  it.each<[CardKind, number]>([
    ["number", 4],
    ["harvests", 6],
    ["chart", 8],
    ["unknown", 999],
  ])("stops %s at its largest and at the edge of the grid", (kind, h) => {
    expect(cardOf(resizeCard(start, "b", kind, { w: 50, h: 5000 }), "b")).toEqual(at("b", 4, 0, 8, h));
  });

  it("changes nothing for a card that isn't there", () => {
    expect(resizeCard(start, "z", "number", { w: 6 })).toEqual(start);
  });
});

describe("arrange", () => {
  it("receives a new card dragged from the gallery, and forgets it when it leaves", () => {
    const start = [at("a", 0, 0, 4, 2)];
    expect(arrange(start, "new", grid(2, 0, 4, 2))).toEqual([at("a", 0, 2, 4, 2), at("new", 2, 0, 4, 2)]);
    expect(start).toEqual([at("a", 0, 0, 4, 2)]);
  });

  it("brings any place inside the grid", () => {
    expect(arrange([], "a", grid(Number.NaN, 1.4, 40, -2))).toEqual([at("a", 0, 1, 12, 1)]);
  });
});

describe("keyboard steps", () => {
  it.each<[Direction, number, number]>([
    ["left", -1, 0],
    ["right", 1, 0],
    ["up", 0, -1],
    ["down", 0, 1],
  ])("moves and resizes one cell to %s", (direction, x, y) => {
    expect(moveStep(at("a", 4, 4, 4, 3), direction)).toEqual({ x: 4 + x, y: 4 + y });
    expect(resizeStep(at("a", 4, 4, 4, 3), direction)).toEqual({ w: 4 + x, h: 3 + y });
  });
});

describe("closeEmptyRows", () => {
  it("closes only the rows with nothing in their 12 cells", () => {
    const cards = [at("a", 0, 9, 4, 2), at("b", 4, 2, 4, 4), at("c", 0, 4, 4, 1)];
    expect(closeEmptyRows(cards)).toEqual([at("a", 0, 4, 4, 2), at("b", 4, 0, 4, 4), at("c", 0, 2, 4, 1)]);
  });
});

describe("freePlace", () => {
  const size = { w: 4, h: 2 };

  it("starts an empty grid", () => {
    expect(freePlace([], size)).toEqual(grid(0, 0, 4, 2));
  });

  it("goes beside the last card when it fits, and to the next row when it doesn't", () => {
    expect(freePlace([at("a", 0, 0, 4, 2)], size)).toEqual(grid(4, 0, 4, 2));
    expect(freePlace([at("a", 0, 0, 10, 2)], size)).toEqual(grid(0, 2, 4, 2));
  });

  it("doesn't fill a gap before the last card", () => {
    expect(freePlace([at("a", 0, 0, 4, 2), at("b", 0, 5, 12, 2)], size)).toEqual(grid(0, 7, 4, 2));
  });

  it("goes around a tall card that began before the last one", () => {
    expect(freePlace([at("a", 4, 0, 4, 6), at("b", 0, 1, 4, 2)], size)).toEqual(grid(8, 1, 4, 2));
    expect(freePlace([at("a", 6, 0, 6, 6), at("b", 0, 1, 4, 2)], size)).toEqual(grid(0, 3, 4, 2));
  });
});

describe("pointer", () => {
  const measures = { width: 1188, rowHeight: 68, gap: 12 };

  it("finds the cell nearest to the corner of the dragged card", () => {
    expect(cellAt({ x: 0, y: 0 }, measures)).toEqual({ x: 0, y: 0 });
    expect(cellAt({ x: 449, y: 119 }, measures)).toEqual({ x: 4, y: 1 });
    expect(cellAt({ x: 451, y: 121 }, measures)).toEqual({ x: 5, y: 2 });
  });

  it("stays inside the grid", () => {
    expect(cellAt({ x: -80, y: -80 }, measures)).toEqual({ x: 0, y: 0 });
    expect(cellAt({ x: 5000, y: 1e9 }, measures)).toEqual({ x: 11, y: 999 });
    expect(cellAt({ x: 10, y: 10 }, { width: 0, rowHeight: 0, gap: 0 })).toEqual({ x: 0, y: 0 });
  });

  it("finds the size whose corner is nearest to the pointer", () => {
    expect(sizeAt({ x: 788, y: 228 }, { x: 4, y: 1 }, measures)).toEqual({ w: 4, h: 2 });
    expect(sizeAt({ x: 850, y: 270 }, { x: 4, y: 1 }, measures)).toEqual({ w: 5, h: 3 });
    expect(sizeAt({ x: 0, y: 0 }, { x: 4, y: 1 }, measures)).toEqual({ w: 1, h: 1 });
    expect(sizeAt({ x: 5000, y: 228 }, { x: 4, y: 1 }, measures)).toEqual({ w: 8, h: 2 });
  });
});

describe("phoneOrder", () => {
  const cards = [at("a", 0, 2, 4, 2), at("b", 4, 0, 4, 2), at("c", 0, 0, 4, 2), at("d", 8, 0, 4, 2)];
  const ids = (list: readonly { id: string }[]) => list.map((card) => card.id);

  it("follows the reading order by default", () => {
    expect(ids(readingOrder(cards))).toEqual(["c", "b", "d", "a"]);
    expect(ids(phoneOrder(cards))).toEqual(["c", "b", "d", "a"]);
  });

  it("puts first the cards with an order of their own, ties in reading order", () => {
    const phones: Record<string, unknown> = { a: 0, b: 3, d: 3 };
    expect(ids(phoneOrder(cards.map((card) => ({ ...card, phone: phones[card.id] }))))).toEqual(["a", "b", "d", "c"]);
  });

  it.each([-1, 1000, 1.5, "0", null])("ignores the order %s", (phone) => {
    expect(ids(phoneOrder([{ ...cards[0], phone }, cards[1]]))).toEqual(["b", "a"]);
  });
});

describe("random layouts", () => {
  const KINDS: CardKind[] = ["number", "harvests", "chart", "unknown"];
  const seeds = Array.from({ length: 300 }, (_, seed) => seed + 1);

  function randomFrom(seed: number) {
    let state = seed;
    return (min: number, max: number) => {
      state = (state * 48271) % 2147483647;
      return min + (state % (max - min + 1));
    };
  }

  function randomCards(random: ReturnType<typeof randomFrom>, low: number): StoredCard[] {
    return Array.from({ length: random(1, 24) }, (_, index) => ({
      id: `card-${index}`,
      kind: KINDS[random(0, 3)],
      width: random(0, 4),
      grid: random(0, 3) === 0 ? undefined : grid(random(-1, 11), random(-1, 30) + low, random(0, 12), random(0, 9)),
    }));
  }

  function expectSound(cards: readonly PlacedCard[], ids: readonly string[]) {
    expect(cards.map((card) => card.id)).toEqual(ids);
    cards.forEach((card, index) => {
      expect([card.x, card.y, card.w, card.h].every(Number.isInteger)).toBe(true);
      expect(Math.min(card.x, card.y)).toBeGreaterThanOrEqual(0);
      expect(Math.min(card.w, card.h)).toBeGreaterThanOrEqual(1);
      expect(card.x + card.w).toBeLessThanOrEqual(COLUMNS);
      expect(card.y).toBeLessThanOrEqual(MAX_ROW);
      const hit = cards
        .slice(index + 1)
        .filter((b) => card.x < b.x + b.w && b.x < card.x + card.w && card.y < b.y + b.h && b.y < card.y + card.h);
      expect(hit).toEqual([]);
    });
  }

  it.each(seeds)("holds every rule with seed %i", (seed) => {
    const random = randomFrom(seed);
    const low = seed % 5 === 0 ? 970 : 0;
    const cards = randomCards(random, low);
    const ids = cards.map((card) => card.id);
    let start = placeCards(cards);
    expectSound(start, ids);
    expect(placeCards(cards)).toEqual(start);
    expect(placeCards(cards.map((card, index) => ({ ...card, grid: start[index] })))).toEqual(start);
    start.forEach(({ w, h }, index) => {
      const { min, max } = boundsOf(cards[index].kind);
      expect(w >= min.w && w <= max.w && h >= min.h && h <= max.h).toBe(true);
    });

    for (let gesture = 0; gesture < 6; gesture += 1) {
      const { id, kind } = cards[random(0, cards.length - 1)];
      const before = structuredClone(start);
      const active = cardOf(start, id);
      const to = { x: random(0, COLUMNS - active.w), y: random(0, low === 0 ? 40 : MAX_ROW) };
      const moved = moveCard(start, id, to);
      expectSound(moved, ids);
      expect(cardOf(moved, id)).toEqual({ ...active, ...to });
      expect(moveCard(start, id, to)).toEqual(moved);

      const resized = resizeCard(start, id, kind, { w: random(0, 14), h: random(0, 12) });
      expectSound(resized, ids);
      expect(cardOf(resized, id)).toMatchObject({ x: active.x, y: active.y });

      for (const next of [moved, resized]) {
        next.forEach((card, index) => {
          if (card.id === id) return;
          const { x, w, h } = start[index];
          expect(card).toEqual({ id: card.id, x: low === 0 ? x : card.x, y: card.y, w, h });
          if (low === 0) expect(card.y).toBeGreaterThanOrEqual(start[index].y);
        });
      }

      expect(moveCard(start, id, active)).toEqual(start);
      expect(resizeCard(start, id, kind, active)).toEqual(start);
      expect(start).toEqual(before);

      const closed = closeEmptyRows(moved);
      expectSound(closed, ids);
      expect(closeEmptyRows(closed)).toEqual(closed);
      const bottom = Math.max(...closed.map((card) => card.y + card.h));
      for (let row = 0; row < bottom; row += 1) {
        expect(closed.some((card) => card.y <= row && row < card.y + card.h)).toBe(true);
      }
      const byReading = readingOrder(moved).map((card) => card.id);
      expect(readingOrder(closed).map((card) => card.id)).toEqual(byReading);

      const free = freePlace(moved, { w: random(1, 12), h: random(1, 8) });
      const added = [...moved, { id: "new", ...free }];
      expectSound(added, [...ids, "new"]);
      if (low === 0) expect(readingOrder(added).at(-1)?.id).toBe("new");
      expect(arrange(moved, "new", free)).toEqual(added);
      start = random(0, 1) === 0 ? moved : resized;
    }
  });
});

describe("softer dragging", () => {
  const measures = { width: 1184, rowHeight: 80, gap: 16 };

  it("keeps the last cell near the border between two cells", () => {
    expect(cellAt({ x: 260, y: 0 }, measures, { x: 2, y: 0 }).x).toBe(2);
    expect(cellAt({ x: 240, y: 0 }, measures, { x: 3, y: 0 }).x).toBe(3);
    expect(cellAt({ x: 270, y: 0 }, measures, { x: 2, y: 0 }).x).toBe(3);
    expect(cellAt({ x: 260, y: 0 }, measures).x).toBe(3);
    expect(sizeAt({ x: 444, y: 160 }, { x: 0, y: 0 }, measures, { w: 4, h: 2 })).toEqual({ w: 4, h: 2 });
  });

  it("scrolls faster the deeper the pointer is in the edge, up to a limit", () => {
    expect([scrollStep(-1), scrollStep(0), scrollStep(1), scrollStep(43), scrollStep(400)]).toEqual([0, 0, 2, 12, 24]);
  });
});
