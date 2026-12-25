import { useReducer } from "react";

import type { LayoutCard } from "../../api/types";
import {
  arrange,
  closeEmptyRows,
  COLUMNS,
  freePlace,
  moveStep,
  resizeCard,
  type CardKind,
  type Direction,
  type Place,
  type PlacedCard,
} from "./geometry";
import { firstSize, kindOf, phoneIds } from "./placed-cards";

type Places = readonly PlacedCard[];
type Cards = readonly LayoutCard[];
export type Gesture = { id: string; target: Place; places: Places; card?: LayoutCard };
type StepKind = "edit" | "order";
export type Draft = {
  first: Places;
  dropped: Places;
  cards: Cards;
  history: readonly { id: string; places: Places; cards: Cards; by?: StepKind }[];
  gesture: Gesture | null;
};
type DraftAction =
  | { type: "take"; id: string }
  | { type: "move"; direction: Direction }
  | { type: "place"; kind: CardKind; to: Partial<Place> }
  | { type: "carry"; card: LayoutCard }
  | { type: "out" }
  | { type: "add"; card: LayoutCard }
  | { type: "edit"; card: LayoutCard }
  | { type: "order"; id: string; ids: readonly string[] }
  | { type: "remove"; id: string }
  | { type: "drop" }
  | { type: "put_back" }
  | { type: "undo" };

export function isSamePlaces(one: Places, other: Places): boolean {
  if (one.length !== other.length) return false;
  return one.every((card, index) => {
    const { x, y, w, h } = other[index];
    return card.x === x && card.y === y && card.w === w && card.h === h;
  });
}

export function isSameCards(one: Cards, other: Cards): boolean {
  if (one.length !== other.length) return false;
  return one.every((card, index) => card === other[index] || JSON.stringify(card) === JSON.stringify(other[index]));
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

export function placeGesture(start: Places, gesture: Gesture, kind: CardKind, to: Partial<Place>): Gesture {
  const { target, id } = gesture;
  const [place] = resizeCard([{ ...target, ...to, id }], id, kind, {});
  return settle(start, gesture, place);
}

export function placesOf({ gesture, dropped }: Draft): Places {
  return gesture?.places ?? dropped;
}

export function cardsOf({ gesture, cards }: Draft): Cards {
  return gesture?.card ? [...cards, gesture.card] : cards;
}

export function startDraft(places: Places, cards: Cards = []): Draft {
  return { first: places, dropped: places, cards, history: [], gesture: null };
}

function step(draft: Draft, id: string, next: { dropped: Places; cards: Cards }, by?: StepKind): Draft {
  const { dropped: places, cards, history } = draft;
  return { ...draft, ...next, history: [...history, { id, places, cards, by }], gesture: null };
}

function edit(draft: Draft, card: LayoutCard): Draft {
  if (!draft.dropped.some(({ id }) => id === card.id)) return draft;
  const last = draft.history.at(-1);
  const isSameEdit = last?.by === "edit" && last.id === card.id;
  const next = {
    dropped: closeEmptyRows(resizeCard(isSameEdit ? last.places : draft.dropped, card.id, kindOf(card), {})),
    cards: draft.cards.map((item) => (item.id === card.id ? card : item)),
  };
  if (!isSameEdit) return step(draft, card.id, next, "edit");
  const isBack = isSameCards(next.cards, last.cards) && isSamePlaces(next.dropped, last.places);
  return { ...draft, ...next, history: isBack ? draft.history.slice(0, -1) : draft.history };
}

function order(draft: Draft, id: string, ids: readonly string[]): Draft {
  const last = draft.history.at(-1);
  const isBack = last?.by === "order" && phoneIds(last.places, last.cards).every((before, index) => before === ids[index]);
  if (isBack) return { ...draft, cards: last.cards, history: draft.history.slice(0, -1) };
  const cards = draft.cards.map((card) => ({ ...card, phone: ids.indexOf(card.id) }));
  return step(draft, id, { dropped: draft.dropped, cards }, "order");
}

export function changeDraft(draft: Draft, action: DraftAction): Draft {
  const { dropped, gesture } = draft;
  switch (action.type) {
    case "take": {
      const settled = changeDraft(draft, { type: "drop" });
      const target = settled.dropped.find((card) => card.id === action.id);
      return target ? { ...settled, gesture: { id: action.id, target, places: settled.dropped } } : settled;
    }
    case "move":
      return gesture ? { ...draft, gesture: moveGesture(dropped, gesture, action.direction) } : draft;
    case "place":
      return gesture ? { ...draft, gesture: placeGesture(dropped, gesture, action.kind, action.to) } : draft;
    case "carry": {
      const settled = changeDraft(draft, { type: "drop" });
      const { card } = action;
      const target = { x: 0, y: 0, ...firstSize(card) };
      return { ...settled, gesture: { id: card.id, card, target, places: settled.dropped } };
    }
    case "out":
      return gesture ? { ...draft, gesture: { ...gesture, places: dropped } } : draft;
    case "add": {
      const settled = changeDraft(draft, { type: "drop" });
      const { card } = action;
      const place = { id: card.id, ...freePlace(settled.dropped, firstSize(card)) };
      return step(settled, card.id, {
        dropped: closeEmptyRows([...settled.dropped, place]),
        cards: [...settled.cards, card],
      });
    }
    case "edit":
      return edit(changeDraft(draft, { type: "drop" }), action.card);
    case "order":
      return order(changeDraft(draft, { type: "drop" }), action.id, action.ids);
    case "remove": {
      const settled = changeDraft(draft, { type: "drop" });
      const isOther = ({ id }: { id: string }) => id !== action.id;
      return step(settled, action.id, {
        dropped: closeEmptyRows(settled.dropped.filter(isOther)),
        cards: settled.cards.filter(isOther),
      });
    }
    case "drop":
      if (!gesture) return draft;
      if (isSamePlaces(gesture.places, dropped)) return { ...draft, gesture: null };
      return step(draft, gesture.id, { dropped: gesture.places, cards: cardsOf(draft) });
    case "put_back":
      return { ...draft, gesture: null };
    case "undo": {
      const settled = changeDraft(draft, { type: "drop" });
      const last = settled.history.at(-1);
      return last ? { ...settled, dropped: last.places, cards: last.cards, history: settled.history.slice(0, -1) } : settled;
    }
  }
}

export function useDraft(places: Places, cards: Cards) {
  return useReducer(changeDraft, null, () => startDraft(places, cards));
}
