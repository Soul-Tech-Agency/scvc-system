import { useReducer } from "react";

import {
  arrange,
  closeEmptyRows,
  COLUMNS,
  moveStep,
  resizeCard,
  type CardKind,
  type Direction,
  type Place,
  type PlacedCard,
} from "./geometry";

type Places = readonly PlacedCard[];
export type Gesture = { id: string; target: Place; places: Places };
export type Draft = {
  first: Places;
  dropped: Places;
  history: readonly { id: string; places: Places }[];
  gesture: Gesture | null;
};
type DraftAction =
  | { type: "take"; id: string }
  | { type: "move"; direction: Direction }
  | { type: "resize"; kind: CardKind; to: Partial<Place> }
  | { type: "drop" }
  | { type: "put_back" }
  | { type: "undo" };

export function isSamePlaces(one: Places, other: Places): boolean {
  return one.every((card, index) => {
    const { x, y, w, h } = other[index];
    return card.x === x && card.y === y && card.w === w && card.h === h;
  });
}

function settle(start: Places, gesture: Gesture, target: Place): Gesture {
  return { ...gesture, target, places: closeEmptyRows(arrange(start, gesture.id, target)) };
}

export function moveGesture(start: Places, gesture: Gesture, direction: Direction): Gesture {
  const lastRow = start.reduce((bottom, card) => Math.max(bottom, card.y + card.h), 0);
  let target = gesture.target;
  for (;;) {
    target = { ...target, ...moveStep(target, direction) };
    if (target.x < 0 || target.x + target.w > COLUMNS || target.y < 0 || target.y > lastRow) return gesture;
    const next = settle(start, gesture, target);
    if (!isSamePlaces(next.places, gesture.places)) return next;
  }
}

export function resizeGesture(start: Places, gesture: Gesture, kind: CardKind, to: Partial<Place>): Gesture {
  const { target, id } = gesture;
  const [place] = resizeCard([{ ...target, ...to, id }], id, kind, {});
  return settle(start, gesture, place);
}

export function placesOf({ gesture, dropped }: Draft): Places {
  return gesture?.places ?? dropped;
}

export function startDraft(places: Places): Draft {
  return { first: places, dropped: places, history: [], gesture: null };
}

export function changeDraft(draft: Draft, action: DraftAction): Draft {
  const { dropped, gesture, history } = draft;
  switch (action.type) {
    case "take": {
      const settled = changeDraft(draft, { type: "drop" });
      const target = settled.dropped.find((card) => card.id === action.id);
      return target ? { ...settled, gesture: { id: action.id, target, places: settled.dropped } } : settled;
    }
    case "move":
      return gesture ? { ...draft, gesture: moveGesture(dropped, gesture, action.direction) } : draft;
    case "resize":
      return gesture ? { ...draft, gesture: resizeGesture(dropped, gesture, action.kind, action.to) } : draft;
    case "drop":
      if (!gesture) return draft;
      if (isSamePlaces(gesture.places, dropped)) return { ...draft, gesture: null };
      return {
        ...draft,
        dropped: gesture.places,
        history: [...history, { id: gesture.id, places: dropped }],
        gesture: null,
      };
    case "put_back":
      return { ...draft, gesture: null };
    case "undo": {
      const settled = changeDraft(draft, { type: "drop" });
      const last = settled.history.at(-1);
      return last ? { ...settled, dropped: last.places, history: settled.history.slice(0, -1) } : settled;
    }
  }
}

export function useDraft(places: Places) {
  return useReducer(changeDraft, places, startDraft);
}
