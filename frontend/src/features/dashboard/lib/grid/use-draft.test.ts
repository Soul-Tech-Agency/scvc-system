import { describe, expect, it } from "vitest";

import { aCard, cardId, IDS } from "../../test/dashboard-factories";
import type { PlacedCard } from "./geometry";
import { cardsOf, changeDraft, placesOf, startDraft, type Draft } from "./use-draft";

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
    const small = run([take("a"), { type: "place", kind: "number", to: { w: 1, h: 1 } }]);
    expect(seen(small)[0]).toEqual(["a", 0, 0, 3, 2]);
    const large = run([take("a"), { type: "place", kind: "number", to: { w: 30, h: 30 } }]);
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
      else if (kind === 1) draft = changeDraft(draft, { type: "place", kind: "number", to: { w: 3 + next(10), h: 2 + next(3) } });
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

describe("elements added to the draft", () => {
  const [one, two] = [aCard(1), aCard(2)];
  const start = () => startDraft([{ id: one.id, x: 0, y: 0, w: 4, h: 2 }], [one]);
  const ids = (draft: Draft) => cardsOf(draft).map(({ id }) => id);

  it("adds in the first free place after the last one, and undoes it", () => {
    const added = run([{ type: "add", card: two }], start());
    expect(seen(added)).toEqual([[one.id, 0, 0, 4, 2], [two.id, 4, 0, 4, 2]]);
    expect(ids(added)).toEqual([one.id, two.id]);
    const undone = run([{ type: "undo" }], added);
    expect(seen(undone)).toEqual(seen(start()));
    expect(ids(undone)).toEqual([one.id]);
  });

  it("carries a new one over the grid and out of it, and keeps it only when it is dropped inside", () => {
    const inside = run([{ type: "carry", card: two }, { type: "place", kind: "number", to: { x: 0, y: 0 } }], start());
    expect(seen(inside)).toEqual([[one.id, 0, 2, 4, 2], [two.id, 0, 0, 4, 2]]);
    const dropped = run([{ type: "drop" }], inside);
    expect(ids(dropped)).toEqual([one.id, two.id]);
    expect(dropped.history).toHaveLength(1);
    const outside = run([{ type: "out" }, { type: "drop" }], inside);
    expect(seen(outside)).toEqual(seen(start()));
    expect(ids(outside)).toEqual([one.id]);
    expect(outside.history).toEqual([]);
  });

  it("grows an element that starts to show one line per harvest, and the others make room", () => {
    const lines = { ...one, formula: { metric: "inventory.stock", params: { product_id: IDS.corn, harvest: "current" } } };
    const from = run([{ type: "add", card: two }, take(two.id), { type: "place", kind: "number", to: { x: 0, y: 2 } }], start());
    const grown = run([{ type: "edit", card: lines }], from);
    expect(seen(grown)).toEqual([[one.id, 0, 0, 4, 3], [two.id, 0, 3, 4, 2]]);
    expect(seen(run([{ type: "edit", card: one }], grown))).toEqual([[one.id, 0, 0, 4, 2], [two.id, 0, 2, 4, 2]]);
  });

  it.each([
    ["a move", [take(two.id), move("right"), { type: "drop" }]],
    ["an add", [{ type: "add", card: aCard(3) }]],
  ] as const)("keeps the size it grew to when the filter is put back after %s", (_, between) => {
    const lines = { ...one, formula: { metric: "inventory.stock", params: { product_id: IDS.corn, harvest: "current" } } };
    const from = run([{ type: "add", card: two }], start());
    const back = run([{ type: "edit", card: lines }, ...between, { type: "edit", card: one }], from);
    expect(seen(back)[0]).toEqual([one.id, 0, 0, 4, 3]);
    expect(back.history).toHaveLength(4);
    expect(cardsOf(back)[0]).toEqual(one);
  });

  it("counts an edit after an undo as a change of its own", () => {
    const edited = run([{ type: "edit", card: { ...one, title: "A" } }, { type: "undo" }, { type: "edit", card: { ...one, title: "B" } }], start());
    expect(edited.history).toHaveLength(1);
    expect(cardsOf(run([{ type: "undo" }], edited))).toEqual([one]);
  });

  it("leaves nothing to undo when the edits in a row end where they started", () => {
    const typed = run([{ type: "edit", card: { ...one, title: "A" } }, { type: "edit", card: { ...one } }], start());
    expect(typed.history).toEqual([]);
    const later = run([{ type: "edit", card: { ...one, title: "B" } }], typed);
    expect(later.history).toHaveLength(1);
  });

  it("undoes the edits of one element in a row together", () => {
    const edited = run([{ type: "edit", card: { ...one, title: "A" } }, { type: "edit", card: { ...one, title: "AB" } }], start());
    expect(edited.history).toHaveLength(1);
    expect(cardsOf(run([{ type: "undo" }], edited))).toEqual([one]);
  });

  it("takes an added one out and closes its rows", () => {
    const removed = run([{ type: "add", card: two }, { type: "remove", id: cardId(1) }], start());
    expect(seen(removed)).toEqual([[two.id, 4, 0, 4, 2]]);
    expect(ids(removed)).toEqual([two.id]);
  });
});
