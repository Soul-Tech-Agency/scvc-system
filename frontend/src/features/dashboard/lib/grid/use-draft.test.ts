import { describe, expect, it } from "vitest";

import type { PlacedCard } from "./geometry";
import { changeDraft, placesOf, startDraft, type Draft } from "./use-draft";

const TWO: PlacedCard[] = [
  { id: "a", x: 0, y: 0, w: 4, h: 2 },
  { id: "b", x: 0, y: 2, w: 4, h: 2 },
];
type Step = Parameters<typeof changeDraft>[1];
const run = (steps: Step[], from: Draft = startDraft(TWO)) => steps.reduce(changeDraft, from);
const take = (id: string): Step => ({ type: "take", id });
const move = (direction: "left" | "right" | "up" | "down"): Step => ({ type: "move", direction });
const seen = (draft: Draft) => placesOf(draft).map(({ id, x, y, w, h }) => [id, x, y, w, h]);

describe("the draft of the grid", () => {
  it("goes past the card below in one step, and closes the rows left empty", () => {
    expect(seen(run([take("a"), move("down")]))).toEqual([["a", 0, 2, 4, 2], ["b", 0, 0, 4, 2]]);
  });

  it("goes past the card above in one step", () => {
    expect(seen(run([take("b"), move("up")]))).toEqual([["a", 0, 2, 4, 2], ["b", 0, 0, 4, 2]]);
  });

  it("returns everybody when the card comes back before it is dropped", () => {
    const beside: PlacedCard[] = [
      { id: "a", x: 0, y: 0, w: 4, h: 2 },
      { id: "b", x: 4, y: 0, w: 4, h: 2 },
    ];
    const pushed = run([take("a"), move("right"), move("right")], startDraft(beside));
    expect(seen(pushed)).toEqual([["a", 2, 0, 4, 2], ["b", 4, 2, 4, 2]]);
    expect(seen(run([move("left"), move("left"), { type: "drop" }], pushed))).toEqual(seen(startDraft(beside)));
    expect(run([move("left"), move("left"), { type: "drop" }], pushed).history).toEqual([]);
  });

  it.each(["left", "up"] as const)("stops at the edge: %s", (direction) => {
    expect(seen(run([take("a"), move(direction)]))).toEqual(seen(startDraft(TWO)));
  });

  it("stops at the right edge and under the last card", () => {
    const far = run([take("a"), ...Array.from({ length: 20 }, () => move("right"))]);
    expect(seen(far)[0]).toEqual(["a", 8, 0, 4, 2]);
    const low = run([take("a"), ...Array.from({ length: 20 }, () => move("down"))]);
    expect(seen(low)[0]).toEqual(["a", 0, 2, 4, 2]);
  });

  it("resizes within the limits of the card and never over another", () => {
    const small = run([take("a"), { type: "resize", kind: "number", to: { w: 1, h: 1 } }]);
    expect(seen(small)[0]).toEqual(["a", 0, 0, 3, 2]);
    const large = run([take("a"), { type: "resize", kind: "number", to: { w: 30, h: 30 } }]);
    expect(seen(large)).toEqual([["a", 0, 0, 12, 4], ["b", 0, 4, 4, 2]]);
  });

  it("undoes the drops one at a time, back to the start", () => {
    const moved = run([take("a"), move("right"), { type: "drop" }, take("b"), move("right"), move("right"), { type: "drop" }]);
    expect(moved.history).toHaveLength(2);
    const once = run([{ type: "undo" }], moved);
    expect(seen(once)).toEqual([["a", 1, 0, 4, 2], ["b", 0, 2, 4, 2]]);
    expect(seen(run([{ type: "undo" }], once))).toEqual(seen(startDraft(TWO)));
    expect(run([{ type: "undo" }, { type: "undo" }, { type: "undo" }], moved).dropped).toEqual(TWO);
  });

  it("puts only the card in hand back", () => {
    const draft = run([take("a"), move("right"), { type: "drop" }, take("a"), move("right"), { type: "put_back" }]);
    expect(seen(draft)[0]).toEqual(["a", 1, 0, 4, 2]);
  });

  it("drops the card in hand when another is taken", () => {
    const draft = run([take("a"), move("right"), take("b")]);
    expect(draft.history).toHaveLength(1);
    expect(draft.gesture?.id).toBe("b");
  });

  it("never overlaps nor leaves an empty row, whatever the steps", () => {
    const cards: PlacedCard[] = Array.from({ length: 24 }, (_, index) => ({
      id: String(index),
      x: (index % 3) * 4,
      y: Math.floor(index / 3) * 2,
      w: 4,
      h: 2,
    }));
    const directions = ["left", "right", "up", "down"] as const;
    let draft = startDraft(cards);
    let seed = 7;
    const next = (limit: number) => (seed = (seed * 48271) % 2147483647) % limit;
    for (let step = 0; step < 400; step += 1) {
      const kind = next(6);
      if (kind === 0) draft = changeDraft(draft, take(String(next(24))));
      else if (kind === 1) draft = changeDraft(draft, { type: "resize", kind: "number", to: { w: 3 + next(10), h: 2 + next(3) } });
      else draft = changeDraft(draft, move(directions[next(4)]));
      const cells = new Set<string>();
      let count = 0;
      for (const { x, y, w, h } of placesOf(draft)) {
        expect(x >= 0 && x + w <= 12 && y >= 0).toBe(true);
        for (let row = y; row < y + h; row += 1) for (let column = x; column < x + w; column += 1) cells.add(`${column}:${row}`);
        count += w * h;
      }
      expect(cells.size).toBe(count);
      const rows = new Set([...cells].map((cell) => Number(cell.split(":")[1])));
      expect(rows.size).toBe(Math.max(...rows) + 1);
    }
  });
});
